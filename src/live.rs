//! Showing a model while an agent is still writing it. The script so far is
//! cut at its last finished statement and built, over and over, so the person
//! sees each real step as it is made.
use crate::script::{self, Part};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Where each finished top-level statement ends, in bytes.
pub fn statements(src: &str) -> Vec<usize> {
    let b = src.as_bytes();
    let (mut ends, mut depth, mut i, mut start) = (Vec::new(), 0i32, 0, 0);
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                match src[i + 2..].find("*/") {
                    Some(n) => i += n + 4,
                    None => return ends,
                }
                continue;
            }
            q @ (b'"' | b'`') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += 1 + usize::from(b[i] == b'\\');
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' => depth -= 1,
            b'}' => {
                depth -= 1;
                let head = first_word(&src[start..]);
                if depth == 0 && matches!(head, "fn" | "for" | "if" | "while" | "loop" | "private")
                {
                    // An else may still be coming.
                    let rest = src[i + 1..].trim_start();
                    if rest.is_empty() {
                        return ends;
                    }
                    if !(head == "if" && "else".starts_with(&rest[..rest.len().min(4)])) {
                        ends.push(i + 1);
                        start = i + 1;
                    }
                }
            }
            b';' if depth == 0 => {
                ends.push(i + 1);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    ends
}

/// A statement without the comments before it.
fn bare(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if s.starts_with("//") {
            s = s.find('\n').map_or("", |n| &s[n..]);
        } else if let Some(r) = s.strip_prefix("/*") {
            s = r.find("*/").map_or("", |n| &r[n + 2..]);
        } else {
            return s.trim_end();
        }
    }
}
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn first_word(s: &str) -> &str {
    let s = bare(s);
    &s[..s.find(|c| !is_word(c)).unwrap_or(s.len())]
}

/// The variables a statement makes or changes, inside its blocks too.
pub fn changed(statement: &str) -> Vec<&str> {
    let s = bare(statement);
    if s.starts_with("fn ") || s.starts_with("private ") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, _) in s.match_indices('=') {
        let (before, after) = (&s[..i], &s[i + 1..]);
        if after.starts_with('=') || before.ends_with(['=', '<', '>', '!']) {
            continue;
        }
        let name = before
            .trim_end_matches(['+', '-', '&', '*', '/'])
            .trim_end();
        let from = name.rfind(|c| !is_word(c)).map_or(0, |n| n + 1);
        if from < name.len() {
            out.push(&name[from..]);
        }
    }
    out
}

/// Does the statement use this solid up, rather than only measure it?
fn uses(statement: &str, name: &str) -> bool {
    let s = bare(statement);
    s.match_indices(name).any(|(i, _)| {
        let rest = &s[i + name.len()..];
        let whole = !s[..i].ends_with(|c| is_word(c) || c == '.' || c == '"')
            && !rest.starts_with(|c| is_word(c) || c == '"');
        let measured = ["width", "depth", "height", "volume", "min_", "max_"]
            .iter()
            .any(|m| rest.strip_prefix('.').is_some_and(|r| r.starts_with(m)));
        whole && !measured
    })
}

/// Which of the variables so far still stand on their own: not yet joined
/// into, or cut from, something else.
pub fn standing(list: &[&str], name: &str) -> bool {
    let Some(made) = list.iter().rposition(|s| changed(s).contains(&name)) else {
        return false;
    };
    !list[made + 1..].iter().any(|s| uses(s, name))
}

#[derive(Clone)]
pub struct Frame {
    pub rev: u64,
    pub parts: Vec<Part>,
    /// The part being worked on, if it is on show.
    pub active: Option<usize>,
}
#[derive(Default)]
struct State {
    script: String,
    /// Ends of statements waiting to be shown.
    todo: VecDeque<usize>,
    seen: usize,
    busy: bool,
    closed: bool,
    line: String,
    row: usize,
    /// Where each statement written so far ends, the one last begun, and since
    /// when it is being built.
    ends: Vec<usize>,
    step: usize,
    since: Option<Instant>,
    frame: Option<Arc<Frame>>,
}
/// The model in the making.
#[derive(Default)]
pub struct Live {
    state: Mutex<State>,
    news: Condvar,
}

impl Live {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The script as far as it is written.
    pub fn write(&self, script: &str) {
        let mut s = self.lock();
        // The closing fence can arrive in pieces; that is not another script.
        if !script.starts_with(s.script.trim_end_matches(['`', '\n', ';'])) {
            (s.seen, s.busy, s.step, s.since) = (0, false, 0, None);
            s.todo.clear();
        }
        s.script = script.into();
        let ends = statements(script);
        let from = s.seen;
        s.todo.extend(ends.iter().filter(|e| **e > from));
        s.seen = ends.last().copied().unwrap_or(s.seen).max(s.seen);
        s.ends = ends;
        self.news.notify_all();
    }
    /// Begin a new script; what is on show stays until its first piece.
    pub fn clear(&self) {
        let rev = self.lock().frame.as_ref().map_or(0, |f| f.rev);
        *self.lock() = State {
            frame: (rev > 0).then(|| {
                Arc::new(Frame {
                    rev,
                    parts: Vec::new(),
                    active: None,
                })
            }),
            ..Default::default()
        };
        self.news.notify_all();
    }
    pub fn close(&self) {
        self.lock().closed = true;
        self.news.notify_all();
    }
    /// Wait for the picture to catch up with the writing.
    pub fn settle(&self, most: Duration, stop: &AtomicBool) {
        let end = Instant::now() + most;
        while Instant::now() < end && !stop.load(Ordering::Relaxed) {
            let s = self.lock();
            if s.closed || (s.todo.is_empty() && !s.busy) {
                return;
            }
            drop(s);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    pub fn frame(&self) -> Option<Arc<Frame>> {
        self.lock().frame.clone()
    }
    /// The script so far, the statement being shown and its line number.
    pub fn text(&self) -> (String, String, usize) {
        let s = self.lock();
        (s.script.clone(), s.line.clone(), s.row)
    }

    /// The step on show, how many are written so far, and how long the one
    /// being built has taken. How many are still to come nobody knows.
    pub fn progress(&self) -> (usize, usize, Duration) {
        let s = self.lock();
        (
            s.step,
            s.ends.len(),
            s.since.map_or(Duration::ZERO, |t| t.elapsed()),
        )
    }

    /// Build each step in turn until closed. Runs on a thread of its own.
    pub fn run(&self, stop: &Arc<AtomicBool>) {
        loop {
            let (script, end, late) = {
                let mut s = self.lock();
                loop {
                    if s.closed || stop.load(Ordering::Relaxed) {
                        return;
                    }
                    // A whole script at once plays in about thirty steps.
                    while s.todo.len() > 30 {
                        let skip = s.todo.len() / 30;
                        s.todo.drain(..skip);
                    }
                    if let Some(end) = s.todo.pop_front() {
                        s.busy = true;
                        s.step = s.ends.partition_point(|e| *e <= end);
                        s.since = Some(Instant::now());
                        let from = s.script[..end - 1].rfind([';', '}']).map_or(0, |i| i + 1);
                        let line = bare(&s.script[from..end])
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim();
                        s.line = line.chars().take(140).collect();
                        let at = s.script[..end].rfind(&s.line).unwrap_or(from);
                        s.row = s.script[..at].matches('\n').count() + 1;
                        break (s.script[..end].to_string(), end, s.todo.len());
                    }
                    s.busy = false;
                    s = self
                        .news
                        .wait_timeout(s, Duration::from_millis(200))
                        .map_or_else(|e| e.into_inner().0, |r| r.0);
                }
            };
            let began = Instant::now();
            let shown = script::preview(&script, stop.clone())
                .ok()
                .filter(|p| !p.0.is_empty());
            let mut s = self.lock();
            s.since = None;
            // Something else may have been started meanwhile.
            let current = s.script.get(..end) == Some(script.as_str());
            if let (true, Some((parts, active))) = (current, shown) {
                let rev = s.frame.as_ref().map_or(0, |f| f.rev) + 1;
                s.frame = Some(Arc::new(Frame { rev, parts, active }));
                drop(s);
                // Slow enough to follow, quick enough not to hold anything up.
                let pace = Duration::from_millis((4000 / (late as u64 + 1)).clamp(100, 320));
                std::thread::sleep(pace.saturating_sub(began.elapsed()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "// A box; with a hole\nlet w = param(\"w;\", 20.0, 5.0, 40.0);\nfn peg(h) { cylinder(2, h); cylinder(2, h) }\nlet body = box(w, 20, 5);\nlet hole = cylinder(3, 9);\nif w > 5.0 { body -= hole; } else { body += hole; }\nfor i in 0..2 { body += peg(9 + i); }\npart(\"Lid\", box(5, 5, 1).move(0, 0, 9));\nbody";

    #[test]
    fn cuts_only_where_a_statement_ends() {
        let e = statements(SRC);
        let list: Vec<&str> = (0..e.len())
            .map(|i| bare(&SRC[if i == 0 { 0 } else { e[i - 1] }..e[i]]))
            .collect();
        assert_eq!(list.len(), 7, "{list:?}");
        assert!(
            list[0].starts_with("let w")
                && list[1].starts_with("fn peg")
                && list[4].ends_with("+= hole; }")
        );
        // Cut anywhere, it never sees more statements than there are, or a half one.
        for n in 0..SRC.len() {
            assert!(
                statements(&SRC[..n]).iter().all(|x| e.contains(x)),
                "at {n}: {:?}",
                &SRC[..n]
            );
        }
    }
    #[test]
    fn knows_what_is_being_worked_on() {
        assert_eq!(changed("// note\nlet a = box(1, 2, 3);"), ["a"]);
        assert_eq!(changed(" body -= hole;"), ["body"]);
        assert_eq!(changed("if a == b { body += c; }"), ["body"]);
        assert!(changed("part(\"a\", b);").is_empty());
        assert!(changed("fn peg(h) { let a = box(h, h, h); a }").is_empty());
        let list = [
            "let hole = cylinder(1, 2);",
            "let body = box(9, 9, hole.height);",
            "body -= hole;",
        ];
        assert!(standing(&list[..2], "hole"));
        assert!(!standing(&list, "hole"));
        assert!(standing(&list, "body"));
    }
    #[test]
    fn grows_with_the_script_and_shows_every_step() {
        let (live, stop) = (Live::default(), Arc::new(AtomicBool::new(false)));
        std::thread::scope(|t| {
            t.spawn(|| live.run(&stop));
            let mut seen: Vec<(u64, usize, Option<usize>)> = Vec::new();
            for n in (0..SRC.len()).step_by(9).chain([SRC.len()]) {
                live.write(&SRC[..n]);
                live.settle(Duration::from_secs(9), &stop);
                if let Some(f) = live
                    .frame()
                    .filter(|f| seen.last().is_none_or(|(r, ..)| *r != f.rev))
                {
                    seen.push((f.rev, f.parts.len(), f.active));
                }
            }
            // The last line needs no semicolon, and half a fence is no new script.
            let rev = live.frame().unwrap().rev;
            live.write(&format!("{SRC}\n``"));
            live.write(&format!("{SRC}\n;"));
            live.settle(Duration::from_secs(9), &stop);
            assert_eq!(
                (live.frame().unwrap().rev, live.text().1.as_str()),
                (rev + 1, "body")
            );
            live.close();
            // The box; box and cutter; cut; pegs; then the lid on its own beside it.
            assert_eq!(
                seen.iter().map(|s| s.1).collect::<Vec<_>>(),
                [1, 2, 1, 1, 2],
                "{seen:?}"
            );
            assert_eq!(live.text().2, 9);
            // All of it is on show, and nothing is being waited for.
            let (step, steps, took) = live.progress();
            assert_eq!((step, steps, took), (steps, 8, Duration::ZERO));
        });
    }
    #[test]
    fn a_whole_script_at_once_plays_and_a_new_one_starts_over() {
        let (live, stop) = (Live::default(), Arc::new(AtomicBool::new(false)));
        let long: String = (0..90)
            .map(|i| format!("let a{i} = box({}, 1, 1);\n", i + 1))
            .collect();
        std::thread::scope(|t| {
            t.spawn(|| live.run(&stop));
            live.write(&long);
            live.settle(Duration::from_secs(20), &stop);
            let rev = live.frame().unwrap().rev;
            assert!((15..=60).contains(&rev), "{rev} steps");
            live.clear();
            live.write("let b = box(1, 1, 1); let c = b;");
            live.settle(Duration::from_secs(9), &stop);
            assert!(live.frame().unwrap().rev > rev);
            live.close();
        });
    }
}
