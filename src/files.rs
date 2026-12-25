//! CAD files opened for a model, and the copies kept with it.
//!
//! A script names a file, `import_part("motor 1f0a22c4.step", "shaft")`, and
//! never a place on the disk: agents write scripts. The app opens the file,
//! keeps a copy in its own folder, and puts one in "<model> files" next to
//! every saved model that uses it. The number in the name comes from what is
//! in the file, so one file can't be taken for another of the same name.
use crate::import::{self, CANCELLED, Import, Options, UnitFrom};
use crate::script::Turn;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

/// Files that have been read, by the name scripts know them by.
static SHELF: RwLock<BTreeMap<String, Arc<Import>>> = RwLock::new(BTreeMap::new());
/// Folders with copies, the newest last.
static FOLDERS: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());
/// The file on show in the window, until it is taken or put away.
static OPEN: Mutex<Option<Waiting>> = Mutex::new(None);
static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// How far reading is, in thousandths.
static PROGRESS: AtomicU32 = AtomicU32::new(0);
/// Dropped files come through the window whole, which has its limits.
const MOST_DROPPED: usize = 200_000_000;

struct Waiting {
    name: String,
    data: Vec<u8>,
    file: Arc<Import>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the app keeps its copies.
pub fn folder(dir: &Path) -> PathBuf {
    dir.join("files")
}
/// Where a saved model keeps its own.
pub fn beside(model: &Path) -> PathBuf {
    let stem = model.file_stem().unwrap_or_default().to_string_lossy();
    model.with_file_name(format!("{stem} files"))
}
/// Copies in this folder can be used from now on.
pub fn look_in(folder: PathBuf) {
    let mut l = FOLDERS.write().unwrap_or_else(|e| e.into_inner());
    l.retain(|f| *f != folder);
    l.push(folder);
}

/// A name as it can stand in a script.
fn tidy(name: &str) -> String {
    let plain = |c: char| match c {
        '"' => '\'',
        '/' | '\\' | ':' => ' ',
        c if c.is_control() => ' ',
        c => c,
    };
    let s: String = name.chars().map(plain).collect();
    s.trim_start_matches(['.', ' ']).trim_end().to_string()
}

fn mark(data: &[u8]) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, data);
    d.as_ref()[..4].iter().map(|b| format!("{b:02x}")).collect()
}
/// "motor.step" with the mark of what is in it: "motor 1f0a22c4.step".
fn marked(name: &str, data: &[u8]) -> String {
    let name = tidy(name);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "cad"));
    // Opened from the copy beside a model, it has its mark already.
    let stem = match stem.rsplit_once(' ') {
        Some((s, m)) if m == mark(data) => s,
        _ => stem,
    };
    format!("{} {}.{}", stem.trim(), mark(data), ext.to_lowercase())
}
/// Whether this is what the name was given for. A name without a mark, written
/// by hand, takes any file.
fn fits(name: &str, data: &[u8]) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |n| n.0);
    match stem.rsplit_once(' ') {
        Some((_, m)) if m.len() == 8 && m.bytes().all(|b| b.is_ascii_hexdigit()) => m == mark(data),
        _ => true,
    }
}

/// The files a script names.
pub(crate) fn named(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut calls: Vec<_> = ["import_part", "import_sketch"]
        .iter()
        .flat_map(|w| src.match_indices(w))
        .collect();
    calls.sort_unstable();
    for (i, w) in calls {
        let rest = src[i + w.len()..].trim_start().strip_prefix('(');
        let rest = rest.and_then(|r| r.trim_start().strip_prefix('"'));
        if let Some((name, _)) = rest.and_then(|r| r.split_once('"'))
            && !out.iter().any(|n| n == name)
        {
            out.push(name.into());
        }
    }
    out
}

/// A file by its name in a script, read if it hasn't been yet.
fn get(name: &str, cancel: &AtomicBool) -> Result<Arc<Import>, String> {
    // One at a time: the model and its pieces are often built side by side.
    static READING: Mutex<()> = Mutex::new(());
    let kept = || {
        let shelf = SHELF.read().unwrap_or_else(|e| e.into_inner());
        shelf.get(name).cloned()
    };
    if let Some(f) = kept() {
        return Ok(f);
    }
    let _alone = lock(&READING);
    if let Some(f) = kept() {
        return Ok(f);
    }
    if name != tidy(name) || name.is_empty() {
        return Err(format!(
            "\"{name}\" is not the name of a file opened in Tessel"
        ));
    }
    let folders = FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mut changed = false;
    for f in folders.iter().rev() {
        let Ok(data) = std::fs::read(f.join(name)) else {
            continue;
        };
        if !fits(name, &data) {
            changed = true;
            continue;
        }
        let options = Options::default();
        let file = Arc::new(import::read_bytes(name, &data, &options, cancel, &|_| {})?);
        put(name, &file);
        return Ok(file);
    }
    Err(if changed {
        format!(
            "The CAD file \"{name}\" has changed since this model was made with it. Open the new file to use it instead"
        )
    } else {
        format!(
            "The CAD file \"{name}\" is missing. A saved model keeps its CAD files in a folder beside it: \"bracket.rhai\" has \"bracket files\". Put the file back in this model's folder and open the model again"
        )
    })
}
fn put(name: &str, f: &Arc<Import>) {
    let mut shelf = SHELF.write().unwrap_or_else(|e| e.into_inner());
    shelf.insert(name.into(), f.clone());
}

/// Reads what a script will ask for, before its time starts to count. What
/// can't be read is told when the script comes to it.
pub(crate) fn ready(src: &str, cancel: &AtomicBool) {
    for name in named(src) {
        let _ = get(&name, cancel);
    }
}

/// Imported solids of a file that a part still is, only moved, turned or sized.
#[derive(Clone)]
pub struct Curves {
    // Without the engine there are no true curves to keep.
    #[cfg_attr(not(feature = "exact"), allow(dead_code))]
    file: Arc<Import>,
    #[cfg_attr(not(feature = "exact"), allow(dead_code))]
    part: usize,
    place: import::Place,
}

impl Curves {
    pub(crate) fn placed(&self, lin: Turn, at: [f64; 3]) -> Curves {
        Curves {
            place: self.place.within(&import::Place { lin, at }),
            ..self.clone()
        }
    }
    #[cfg(not(feature = "exact"))]
    pub fn exact(&self) -> bool {
        false
    }
    /// Whether it has true curves, and stretching has not undone them.
    #[cfg(feature = "exact")]
    pub fn exact(&self) -> bool {
        self.place.even() && self.file.parts[self.part].exact.is_some()
    }
    #[cfg(feature = "exact")]
    pub(crate) fn stored(&self) -> Result<crate::brep::Stored, String> {
        let kept = self.file.parts[self.part].exact.as_ref();
        Ok(kept.ok_or("it has no true curves")?.within(&self.place))
    }
    #[cfg(feature = "exact")]
    pub fn shape(&self) -> Result<crate::brep::Shape, String> {
        self.stored()?.open()
    }
}

/// What `import_part` gives: one solid of the file, or all of them joined.
pub(crate) type Taken = (Vec<Arc<manifold_rust::manifold::Manifold>>, Option<Curves>);
pub(crate) fn part(name: &str, part: Option<&str>, cancel: &AtomicBool) -> Result<Taken, String> {
    let file = get(name, cancel)?;
    let all = file.parts.iter().enumerate();
    let chosen: Vec<_> = all
        .filter(|(_, p)| part.is_none_or(|n| tidy(&p.name) == n))
        .collect();
    if chosen.is_empty() {
        let mut names: Vec<_> = file.parts.iter().map(|p| tidy(&p.name)).collect();
        let more = names.len().saturating_sub(20);
        names.truncate(20);
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        return Err(format!(
            "\"{name}\" has no part of that name. It has {}{more}",
            names.join(", ")
        ));
    }
    let mut out = Vec::new();
    for (_, p) in &chosen {
        let Some(s) = &p.solid else {
            return Err(format!(
                "\"{}\" in \"{name}\" is not a closed solid, so it can't be modelled with: it has {}",
                p.name,
                p.faults.list().join(", ")
            ));
        };
        out.push(s.clone());
    }
    let curves = (chosen.len() == 1).then(|| Curves {
        file: file.clone(),
        part: chosen[0].0,
        place: import::Place::HERE,
    });
    Ok((out, curves))
}

/// What `import_sketch` gives: the areas of an SVG, about the origin.
pub(crate) fn flat(
    name: &str,
    cancel: &AtomicBool,
) -> Result<manifold_rust::cross_section::CrossSection, String> {
    let file = get(name, cancel)?;
    match (
        file.format,
        file.parts.first().and_then(|p| p.solid.as_ref()),
    ) {
        // It is kept as a sheet of 1 mm.
        ("SVG", Some(s)) => Ok(s.slice(0.5)),
        ("SVG", None) => Err(format!(
            "The outlines in \"{name}\" cross in a way that makes no area"
        )),
        _ => Err(format!(
            "\"{name}\" is a solid, not a flat drawing. Use import_part for it"
        )),
    }
}

/// A model is being opened from here: its CAD files come along.
pub fn opened(model: &Path, src: &str, dir: &Path) {
    let (from, to) = (beside(model), folder(dir));
    for name in named(src).iter().filter(|n| **n == tidy(n)) {
        let Ok(data) = std::fs::read(from.join(name)) else {
            continue;
        };
        if fits(name, &data) && std::fs::read(to.join(name)).ok().as_ref() != Some(&data) {
            let done = std::fs::create_dir_all(&to)
                .map_err(|e| e.to_string())
                .and_then(|_| crate::api::write(&to.join(name), &data));
            if done.is_ok() {
                let mut shelf = SHELF.write().unwrap_or_else(|e| e.into_inner());
                shelf.remove(name);
            }
        }
    }
}

/// A model was saved here: copies of its CAD files go next to it.
pub fn saved(model: &Path, src: &str) -> Result<(), String> {
    let to = beside(model);
    let folders = FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mut missing = Vec::new();
    for name in named(src).into_iter().filter(|n| *n == tidy(n)) {
        let have = |f: &PathBuf| std::fs::read(f.join(&name)).ok().filter(|d| fits(&name, d));
        let Some(data) = folders.iter().rev().find_map(have) else {
            if have(&to).is_none() {
                missing.push(format!("\"{name}\""));
            }
            continue;
        };
        if std::fs::read(to.join(&name)).ok().as_ref() != Some(&data) {
            std::fs::create_dir_all(&to)
                .map_err(|e| format!("Could not make {}: {e}", to.display()))?;
            crate::api::write(&to.join(&name), &data)?;
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The model is saved, but without these CAD files, which are missing: {}. Open them again to keep them with it.",
        missing.join(", ")
    ))
}

/// The copy of a file by the name scripts know it by.
pub(crate) fn copy(name: &str) -> Option<Vec<u8>> {
    if name.is_empty() || name != tidy(name) {
        return None;
    }
    let folders = FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone();
    let have = |f: &PathBuf| std::fs::read(f.join(name)).ok().filter(|d| fits(name, d));
    folders.iter().rev().find_map(have)
}
/// Takes in the copy that came with a project, if it is what its name says.
pub(crate) fn bring(dir: &Path, name: &str, data: &[u8]) -> bool {
    if name.is_empty() || name != tidy(name) || !fits(name, data) {
        return false;
    }
    let to = folder(dir);
    if std::fs::read(to.join(name)).is_ok_and(|d| d == data) {
        return true;
    }
    let done = std::fs::create_dir_all(&to).is_ok()
        && crate::project::disk::quick(&to.join(name), data).is_ok();
    let mut shelf = SHELF.write().unwrap_or_else(|e| e.into_inner());
    shelf.remove(name);
    done
}

/// The calls of the window: open a file, watch or stop that, and take it.
pub(crate) fn call(name: &str, a: &Value, dir: &Path) -> Result<Value, String> {
    match name {
        "import_open" => {
            let stop = Arc::new(AtomicBool::new(false));
            if let Some(old) = lock(&STOP).replace(stop.clone()) {
                old.store(true, Relaxed);
            }
            PROGRESS.store(0, Relaxed);
            *lock(&OPEN) = None;
            let (name, data) = if let Some(p) = a["path"].as_str() {
                let p = Path::new(p);
                import::small_enough(p)?;
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                let data = std::fs::read(p).map_err(|e| {
                    format!("Could not open {name}: {}", crate::project::disk::why(&e))
                })?;
                (name.into_owned(), data)
            } else {
                let data = a["data"].as_str().ok_or("There is no file to open.")?;
                if data.len() / 4 * 3 > MOST_DROPPED {
                    return Err(
                        "That file is too large to drop here. Use Open in the File menu.".into(),
                    );
                }
                let name = a["name"].as_str().unwrap_or("dropped");
                (name.into(), crate::api::from_base64(data))
            };
            let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
            let watch = |p: f32| PROGRESS.store((p * 1000.0) as u32, Relaxed);
            let r = std::panic::catch_unwind(|| {
                import::read_bytes(stem, &data, &Options::default(), &stop, &watch)
            });
            let r = r.map_err(|_| "Tessel could not make sense of that file.".to_string())?;
            // What the ending says helps when the contents say nothing.
            let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
            let file = r.map_err(|e| match import::refuse::by_ending(&end) {
                Some(why) if e.starts_with("this is not a kind") => why,
                _ => e,
            })?;
            let told = told(&name, &file);
            let mut open = lock(&OPEN);
            if stop.load(Relaxed) {
                return Err(CANCELLED.into());
            }
            *open = Some(Waiting {
                name,
                data,
                file: Arc::new(file),
            });
            Ok(told)
        }
        // Makes solids of the parts that are none. What comes out is a new file.
        "import_mend" => {
            let (name, file) = {
                let open = lock(&OPEN);
                let w = open.as_ref().ok_or("Open the file again.")?;
                (w.name.clone(), w.file.clone())
            };
            let stop = Arc::new(AtomicBool::new(false));
            if let Some(old) = lock(&STOP).replace(stop.clone()) {
                old.store(true, Relaxed);
            }
            PROGRESS.store(0, Relaxed);
            let watch = |p: f32| PROGRESS.store((p * 1000.0) as u32, Relaxed);
            let (new, did) = import::mended(&file, &stop, &watch)?;
            let did: Vec<Value> = did
                .into_iter()
                .map(|(part, r)| match r {
                    Ok(did) => json!({"part": part, "did": did}),
                    Err(why) => json!({"part": part, "error": why}),
                })
                .collect();
            let parts: Vec<_> = new.parts.iter().map(import::Imported::part).collect();
            let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
            let name = format!("{stem} mended.3mf");
            let mut v = told(&name, &new);
            v["mended"] = json!(did);
            let data = crate::export::threemf(&parts);
            let mut open = lock(&OPEN);
            if stop.load(Relaxed) {
                return Err(CANCELLED.into());
            }
            // Read back from the very bytes that are kept, so that scripts find
            // the same parts by the same names later on.
            let none = AtomicBool::new(false);
            let file = Arc::new(import::read_bytes(
                stem,
                &data,
                &Options::default(),
                &none,
                &|_| {},
            )?);
            *open = Some(Waiting { name, data, file });
            Ok(v)
        }
        // A dropped file comes in pieces, as the window can't hold a large one
        // twice. The last piece gives its place on the disk.
        "import_feed" => {
            let (id, n) = (
                a["id"].as_u64().unwrap_or(0),
                a["name"].as_str().unwrap_or(""),
            );
            let at = a["at"].as_u64().unwrap_or(0);
            let name = match tidy(n) {
                n if n.is_empty() => "dropped".into(),
                n => n,
            };
            let to = dir.join("incoming").join(id.to_string());
            let bad = |e: std::io::Error| {
                let why = crate::project::disk::why(&e);
                format!("{name} could not be taken in: {why}.")
            };
            std::fs::create_dir_all(&to).map_err(bad)?;
            let to = to.join(&name);
            let data = crate::api::from_base64(a["data"].as_str().unwrap_or(""));
            use std::io::{Seek, Write};
            let mut f = std::fs::OpenOptions::new();
            let mut f = f
                .create(true)
                .truncate(false)
                .write(true)
                .open(&to)
                .map_err(bad)?;
            f.set_len(at).map_err(bad)?;
            f.seek(std::io::SeekFrom::Start(at)).map_err(bad)?;
            f.write_all(&data).map_err(bad)?;
            Ok(json!(to))
        }
        // Away with it once it has been read, or was not wanted.
        "import_forget" => {
            let id = a["id"].as_u64().unwrap_or(0).to_string();
            let _ = std::fs::remove_dir_all(dir.join("incoming").join(id));
            Ok(Value::Null)
        }
        "import_progress" => Ok(json!(PROGRESS.load(Relaxed) as f32 / 1000.0)),
        // Also puts away a file that was read and not wanted.
        "import_stop" => {
            if let Some(s) = lock(&STOP).take() {
                s.store(true, Relaxed);
            }
            *lock(&OPEN) = None;
            Ok(Value::Null)
        }
        // Keeps a copy, and gives back the name scripts know it by.
        "import_keep" => {
            let w = lock(&OPEN).take().ok_or("Open the file again.")?;
            let (name, to) = (marked(&w.name, &w.data), folder(dir));
            std::fs::create_dir_all(&to).map_err(|e| format!("Could not keep a copy: {e}"))?;
            crate::api::write(&to.join(&name), &w.data)?;
            put(&name, &w.file);
            Ok(json!(name))
        }
        _ => Err(format!("unknown call {name}")),
    }
}

fn told(name: &str, f: &Import) -> Value {
    let parts: Vec<Value> = f
        .parts
        .iter()
        .map(|p| {
            let (lo, hi) = p.mesh.bounds();
            #[cfg(feature = "exact")]
            let exact = p.exact.is_some();
            #[cfg(not(feature = "exact"))]
            let exact = false;
            json!({"name": tidy(&p.name), "within": p.within, "color": p.color, "min": lo, "max": hi,
                "usable": p.solid.is_some(), "faults": p.faults.list(), "exact": exact})
        })
        .collect();
    json!({"name": tidy(name), "format": f.format, "unit": f.unit, "stated": f.unit_from == UnitFrom::File,
        "parts": parts, "notes": f.notes})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_what_is_in_it() {
        let a = marked("../My \"motor\".STEP", b"one");
        assert!(a.starts_with("My 'motor' ") || a.contains("'motor'"), "{a}");
        assert_eq!(a, tidy(&a));
        assert!(a.ends_with(".step") && fits(&a, b"one") && !fits(&a, b"two"));
        assert_eq!(marked(&a, b"one"), a, "opened from its copy");
        assert!(fits("motor.step", b"anything"), "a name written by hand");
        let src = "let a = import_part(\"a.stl\") + import_part( \"b c.step\", \"x\"); import_part(\"a.stl\")";
        assert_eq!(named(src), ["a.stl", "b c.step"]);
    }
}
