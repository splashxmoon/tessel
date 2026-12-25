//! STEP files as named, coloured parts in their places.
//!
//! What sits where, and what it is called, is worked out here from the file's
//! text (`tree`). Only the solids themselves go to the engine, one at a time,
//! each as a small file of its own. So a name can't land on the wrong solid,
//! and one that can't be read costs that part and not the file.
//!
//! The engine is C++ and a damaged solid can crash it or keep it busy for
//! ever. So it runs in helpers: this same program, started again by `worker`.
//! They can be stopped at any moment, and one that crashes is replaced.
use super::part21::File;
use super::tree::{Found, Tree};
use super::{P, Stored, engine, triangles};
use crate::import::{CANCELLED, Import, Imported, Options, UnitFrom, go_on};
use cadrum::{Solid, Step};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The word that makes this program a helper.
const HELPER: &str = "--tessel-import-worker";
/// Put before every answer, in case the engine prints something of its own.
const MARK: &[u8; 8] = b"\0TESSEL\x01";
/// How long one solid may take: a small file's 45 s, and a large one's more, up
/// to 5 minutes. A damaged solid can keep the engine busy for ever.
fn slowest(bytes: usize) -> Duration {
    Duration::from_secs((45 + bytes as u64 / 50_000).min(300))
}

/// The program to start as a helper. Unset, the engine runs in this process.
static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
/// The engine's STEP reader and writer share settings between threads.
pub(super) static STEP: Mutex<()> = Mutex::new(());

/// One solid from the engine: its triangles, and itself.
struct Piece {
    verts: Vec<P>,
    tris: Vec<[u32; 3]>,
    volume: f64,
    exact: Arc<Vec<u8>>,
}
type Answer = Result<Vec<Piece>, String>;
/// An answer as it came, or why the helper did not start.
type Raw = Result<Vec<u8>, String>;

/// Must be the first thing `main` does. Started as a helper, the program does
/// that work and ends here; otherwise it learns that it can be started so.
pub fn worker() {
    if std::env::args().nth(1).as_deref() != Some(HELPER) {
        if let Ok(p) = std::env::current_exe() {
            let _ = PROGRAM.set(p);
        }
        return;
    }
    let (mut from, mut to) = (std::io::stdin().lock(), std::io::stdout().lock());
    // It ends with the program that started it, whose end closes the pipe.
    while let Some((tolerance, text)) = question(&mut from) {
        let a = answered(tolerance, &text);
        let sent = to
            .write_all(MARK)
            .and_then(|_| to.write_all(&(a.len() as u64).to_le_bytes()))
            .and_then(|_| to.write_all(&a))
            .and_then(|_| to.flush());
        if sent.is_err() {
            break;
        }
    }
    std::process::exit(0);
}

/// Another program to use as the helper, for tests and hosts whose own `main`
/// can't call `worker`. It counts only once and only before any import.
pub fn use_program(p: PathBuf) {
    let _ = PROGRAM.set(p);
}

/// In place of a tolerance: the question is a recipe to build.
const BUILD: f64 = -1.0;

fn answered(tolerance: f64, d: &[u8]) -> Vec<u8> {
    if tolerance != BUILD {
        return packed(&solids(d, tolerance));
    }
    match super::build::answer(d) {
        Ok(mut a) => {
            a.insert(0, 1);
            a
        }
        Err(e) => [&[0], e.as_bytes()].concat(),
    }
}

fn question(from: &mut impl Read) -> Option<(f64, Vec<u8>)> {
    let mut b = [0; 8];
    from.read_exact(&mut b).ok()?;
    let tolerance = f64::from_le_bytes(b);
    Some((tolerance, block(from)?))
}

/// A length and as many bytes.
pub(super) fn block(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut b = [0; 8];
    from.read_exact(&mut b).ok()?;
    let n = u64::from_le_bytes(b);
    let mut out = Vec::new();
    from.take(n).read_to_end(&mut out).ok()?;
    (out.len() as u64 == n).then_some(out)
}

/// Reads a small STEP file with one solid in it. No tolerance picks one.
fn solids(text: &[u8], tolerance: f64) -> Answer {
    let made = {
        let _alone = STEP.lock().unwrap_or_else(|e| e.into_inner());
        engine("reading it", || {
            Solid::read_step(&mut &text[..], Step::default())
        })?
    };
    if made.is_empty() {
        return Err("it is not a closed solid".into());
    }
    let one = |s: Solid| {
        let [lo, hi] = s.bounding_box();
        let fit = ((hi - lo).length() * 2e-4).clamp(0.01, 0.5);
        let t = triangles(&s, if tolerance > 0.0 { tolerance } else { fit })?;
        let mut exact = Vec::new();
        engine("keeping it", || Solid::write_brep([&s], &mut exact))?;
        Ok(Piece {
            verts: t.verts,
            tris: t.tris,
            volume: s.volume(),
            exact: Arc::new(exact),
        })
    };
    made.into_iter().map(one).collect()
}

fn packed(a: &Answer) -> Vec<u8> {
    let mut o = Vec::new();
    let count = |o: &mut Vec<u8>, n: usize| o.extend((n as u64).to_le_bytes());
    match a {
        Err(e) => {
            o.push(0);
            o.extend(e.as_bytes());
        }
        Ok(l) => {
            o.push(1);
            count(&mut o, l.len());
            for p in l {
                o.extend(p.volume.to_le_bytes());
                count(&mut o, p.verts.len());
                p.verts
                    .iter()
                    .flatten()
                    .for_each(|x| o.extend(x.to_le_bytes()));
                count(&mut o, p.tris.len());
                p.tris
                    .iter()
                    .flatten()
                    .for_each(|x| o.extend(x.to_le_bytes()));
                count(&mut o, p.exact.len());
                o.extend(p.exact.as_slice());
            }
        }
    }
    o
}

/// None when it isn't whole.
fn unpacked(d: &[u8]) -> Option<Answer> {
    let (ok, mut d) = d.split_first()?;
    if *ok == 0 {
        return Some(Err(String::from_utf8_lossy(d).into_owned()));
    }
    let mut take = |n: usize| {
        let (a, b) = d.split_at_checked(n)?;
        d = b;
        Some(a)
    };
    let word = |b: &[u8]| b.try_into().ok().map(u64::from_le_bytes);
    let mut out = Vec::new();
    for _ in 0..word(take(8)?)? {
        let volume = f64::from_bits(word(take(8)?)?);
        let n = word(take(8)?)? as usize;
        let verts = take(n.checked_mul(24)?)?
            .chunks_exact(24)
            .map(|p| [0, 8, 16].map(|i| f64::from_bits(word(&p[i..i + 8]).unwrap_or(0))))
            .collect();
        let m = word(take(8)?)? as usize;
        let tris: Vec<[u32; 3]> = take(m.checked_mul(12)?)?
            .chunks_exact(12)
            .map(|t| [0, 4, 8].map(|i| u32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]])))
            .collect();
        if tris.iter().flatten().any(|i| *i as usize >= n) {
            return None;
        }
        let k = word(take(8)?)? as usize;
        out.push(Piece {
            verts,
            tris,
            volume,
            exact: Arc::new(take(k)?.to_vec()),
        });
    }
    Some(Ok(out))
}

/// A helper at work, and since when, so another thread can stop it.
#[derive(Default)]
struct Desk {
    child: Mutex<Option<Child>>,
    since: Mutex<Option<Instant>>,
}

impl Desk {
    fn stop(&self) {
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// None when the helper died, whether by itself or because it was stopped.
    fn ask(&self, program: &PathBuf, tolerance: f64, text: &[u8]) -> Option<Raw> {
        let (mut to, mut from) = {
            let mut seat = self.child.lock().unwrap();
            if seat.is_none() {
                let c = Command::new(program)
                    .arg(HELPER)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn();
                match c {
                    Ok(c) => *seat = Some(c),
                    Err(e) => return Some(Err(format!("its helper did not start ({e})"))),
                }
            }
            let c = seat.as_mut()?;
            (c.stdin.take()?, c.stdout.take()?)
        };
        *self.since.lock().unwrap() = Some(Instant::now());
        let got = to
            .write_all(&tolerance.to_le_bytes())
            .and_then(|_| to.write_all(&(text.len() as u64).to_le_bytes()))
            .and_then(|_| to.write_all(text))
            .and_then(|_| to.flush())
            .ok()
            .and_then(|_| {
                let mut last = [0; 8];
                while &last != MARK {
                    last.rotate_left(1);
                    from.read_exact(&mut last[7..]).ok()?;
                }
                block(&mut from).map(Ok)
            });
        *self.since.lock().unwrap() = None;
        if got.is_some()
            && let Some(c) = self.child.lock().unwrap().as_mut()
        {
            c.stdin = Some(to);
            c.stdout = Some(from);
        }
        got
    }
}

/// Every solid of the file, read by the engine.
fn all(
    tree: &Tree,
    jobs: &[(u64, u64)],
    tolerance: f64,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Vec<Answer>, String> {
    let ask = |i: usize| {
        let (solid, rep) = jobs[i];
        Ok((tolerance, tree.alone(solid, rep)?))
    };
    let share = |n: usize| progress(0.1 + 0.8 * n as f32 / jobs.len().max(1) as f32);
    let raw = work(jobs.len(), &ask, slowest(tree.size()), cancel, &share)?;
    let broken = || Err("its helper sent something odd".into());
    Ok(raw
        .into_iter()
        .map(|r| r.and_then(|d| unpacked(&d).unwrap_or_else(broken)))
        .collect())
}

/// Recipes built, each to the bytes `build::answer` gives. Those still going
/// when `cancel` is set are stopped at once.
pub(crate) fn built(
    tasks: &[Vec<u8>],
    most: Duration,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Raw>, String> {
    let ask = |i: usize| Ok((BUILD, tasks[i].clone()));
    let raw = work(tasks.len(), &ask, most, cancel, progress)?;
    let told = |mut d: Vec<u8>| match d.first() {
        Some(1) => {
            d.remove(0);
            Ok(d)
        }
        _ => Err(String::from_utf8_lossy(d.get(1..).unwrap_or(&[])).into_owned()),
    };
    Ok(raw.into_iter().map(|r| r.and_then(told)).collect())
}

/// Puts questions to helpers, several at a time.
fn work(
    n: usize,
    ask: &(dyn Fn(usize) -> Result<(f64, Vec<u8>), String> + Sync),
    most: Duration,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Raw>, String> {
    let Some(program) = PROGRAM.get() else {
        let mut out = Vec::new();
        for i in 0..n {
            go_on(cancel)?;
            out.push(ask(i).map(|(t, d)| answered(t, &d)));
            progress(i + 1);
        }
        return Ok(out);
    };
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let desks: Vec<Desk> = (0..n.min(cores.div_ceil(2)).min(6))
        .map(|_| Desk::default())
        .collect();
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let working = AtomicUsize::new(desks.len());
    let answers: Vec<OnceLock<Raw>> = (0..n).map(|_| OnceLock::new()).collect();
    std::thread::scope(|s| {
        for d in &desks {
            let (next, done, working, answers) = (&next, &done, &working, &answers);
            s.spawn(move || {
                while !cancel.load(Relaxed) {
                    let i = next.fetch_add(1, Relaxed);
                    if i >= n {
                        break;
                    }
                    let started = Instant::now();
                    let a = ask(i).and_then(|(tolerance, t)| {
                        d.ask(program, tolerance, &t).unwrap_or_else(|| {
                            d.stop();
                            Err(if started.elapsed() >= most {
                                format!("it took more than {} s", most.as_secs())
                            } else {
                                "the engine crashed on it".into()
                            })
                        })
                    });
                    let _ = answers[i].set(a);
                    done.fetch_add(1, Relaxed);
                }
                working.fetch_sub(1, Relaxed);
            });
        }
        let mut said = 0;
        while done.load(Relaxed) < n {
            if cancel.load(Relaxed) {
                // Until each has gone: one may be starting at this moment.
                desks.iter().for_each(Desk::stop);
                if working.load(Relaxed) == 0 {
                    break;
                }
            }
            for d in &desks {
                let late = d.since.lock().unwrap().is_some_and(|t| t.elapsed() >= most);
                if late {
                    d.stop();
                }
            }
            let now = done.load(Relaxed);
            if now != said {
                said = now;
                progress(now);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    desks.iter().for_each(Desk::stop);
    go_on(cancel)?;
    Ok(answers
        .into_iter()
        .map(|a| a.into_inner().unwrap_or(Err(CANCELLED.into())))
        .collect())
}

/// Opens a STEP file. The caller names the parts apart and counts faults.
pub(crate) fn step(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Import, String> {
    let file = File::parse(data, cancel)?;
    progress(0.05);
    let mut tree = Tree::new(&file);
    let found = tree.walk(cancel)?;
    let mut notes = std::mem::take(&mut tree.notes);
    progress(0.1);
    if found.is_empty() {
        return Err(match notes.first() {
            Some(n) => format!("the file has no solids to open. {n}"),
            None => "the file has no solids in it".into(),
        });
    }
    // A solid used in many places is read once.
    let mut jobs: Vec<(u64, u64)> = Vec::new();
    let mut job: HashMap<u64, usize> = HashMap::new();
    for f in &found {
        job.entry(f.solid).or_insert_with(|| {
            jobs.push((f.solid, f.rep));
            jobs.len() - 1
        });
    }
    let answers = all(
        &tree,
        &jobs,
        options.tolerance_mm.unwrap_or(0.0),
        cancel,
        progress,
    )?;
    let mut parts = Vec::new();
    let mut lost: Vec<(String, String)> = Vec::new();
    for f in found {
        let Found {
            solid,
            place,
            within,
            color,
            ..
        } = f;
        let own = if f.name.is_empty() { name } else { &f.name };
        let pieces = match &answers[job[&solid]] {
            Ok(p) => p,
            Err(e) => {
                lost.push((own.into(), e.clone()));
                continue;
            }
        };
        for p in pieces {
            let mesh = match place.put(&p.verts, &p.tris) {
                Ok(m) => m,
                Err(e) => {
                    lost.push((own.into(), e));
                    continue;
                }
            };
            let mut part = Imported::new(own.into(), within.clone(), color, mesh);
            part.exact = Some(Stored::new(p.exact.clone(), place));
            parts.push(part);
        }
    }
    if parts.is_empty() {
        let (n, e) = &lost[0];
        return Err(format!("none of its solids could be read. \"{n}\": {e}"));
    }
    for (n, e) in lost.iter().take(20) {
        notes.push(format!("\"{n}\" could not be read and is missing: {e}."));
    }
    if lost.len() > 20 {
        notes.push(format!("{} more could not be read.", lost.len() - 20));
    }
    for (a, (solid, _)) in answers.iter().zip(&jobs) {
        for p in a.iter().flatten() {
            let of_mesh: f64 = p
                .tris
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| super::v(p.verts[i as usize]));
                    a.dot(b.cross(c)) / 6.0
                })
                .sum();
            if (of_mesh - p.volume).abs() > 0.02 * p.volume.abs() {
                notes.push(format!(
                    "The triangles of solid #{solid} hold {of_mesh:.1} mm³ and the solid itself {:.1}. Give a smaller tolerance.",
                    p.volume
                ));
            }
        }
    }
    let (unit, stated) = tree.unit();
    if !stated {
        notes.insert(
            0,
            "The file doesn't say its unit. It was read as millimetres.".into(),
        );
    } else if options.unit.is_some_and(|u| u != unit) {
        notes.push(format!(
            "The file says it is in {}, and that was used.",
            unit.plural()
        ));
    }
    Ok(Import {
        format: "STEP",
        unit,
        unit_from: if stated {
            UnitFrom::File
        } else {
            UnitFrom::Assumed
        },
        parts,
        notes,
    })
}
