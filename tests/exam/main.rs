//! An exam for the agent: twenty jobs with answers that can be measured.
//!
//! The runner hands a job to the real agent through the command line, builds
//! the script it leaves behind, and measures that. What the agent says about
//! its work is never read. It is ignored by default, as it uses the person's
//! own Claude or Codex plan:
//!
//!   cargo test --test exam -- --ignored --nocapture the_agent_sits_the_exam
//!
//! TESSEL_EXAM="plate,gears" picks the jobs, five at most at a time;
//! TESSEL_EXAM_WITH is claude or codex; TESSEL_EXAM_MODEL and
//! TESSEL_EXAM_EFFORT are passed on. Scripts and scores are kept in out/exam/.
//!
//! The other tests check the examiner: a right answer must earn every mark,
//! and a wrong one must lose the mark it should.
mod jobs;
mod marks;

use jobs::{JOBS, Job};
use marks::{Mark, Sheet};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MOST: usize = 5;
/// A mix: a plain part, a fit, an edit, a movement and a goal.
const USUAL: &str = "flange,countersunk,edit holes,crank,shelf bracket";
const PATIENCE: Duration = Duration::from_secs(20 * 60);

fn score(job: &Job, script: &str) -> Vec<Mark> {
    match Sheet::new(script) {
        Ok(mut s) => {
            (job.measure)(&mut s);
            s.marks
        }
        Err(e) => vec![Mark {
            name: "it builds".into(),
            ok: false,
            got: e,
            want: "yes".into(),
        }],
    }
}
fn told(marks: &[Mark]) -> String {
    let line = |m: &Mark| {
        let sign = if m.ok { "ok  " } else { "MISS" };
        format!("  {sign} {}: {} (wanted {})\n", m.name, m.got, m.want)
    };
    marks.iter().map(line).collect()
}

/// Every job at once, and all that is wrong with any of them.
fn each(f: impl Fn(&Job) -> Vec<String> + Sync) -> String {
    use rayon::prelude::*;
    let one = |j: &Job| f(j).iter().map(|b| format!("{}: {b}", j.name)).collect();
    JOBS.par_iter().map(one).collect::<Vec<String>>().concat()
}

#[test]
fn there_are_twenty_jobs_with_names_of_their_own() {
    assert_eq!(JOBS.len(), 20);
    let mut names: Vec<_> = JOBS.iter().map(|j| j.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 20);
    assert!(USUAL.split(',').all(|n| names.contains(&n)));
    assert_eq!(USUAL.split(',').count(), MOST);
}

#[test]
fn a_right_answer_earns_every_mark() {
    for j in JOBS {
        let marks = score(j, j.right);
        assert!(marks.len() >= 2, "{}: too few marks", j.name);
        assert!(marks.iter().all(|m| m.ok), "{}:\n{}", j.name, told(&marks));
    }
}

#[test]
fn a_wrong_answer_loses_the_mark_it_should() {
    let bad = each(|j| {
        let mut bad = Vec::new();
        for (was, is, mark) in j.wrong {
            assert!(j.right.contains(was), "{}: no {was:?}", j.name);
            let marks = score(j, &j.right.replacen(was, is, 1));
            if !marks.iter().any(|m| !m.ok && m.name.contains(mark)) {
                let all = told(&marks);
                bad.push(format!("{was:?} as {is:?} should lose {mark:?}\n{all}"));
            }
        }
        assert!(!j.wrong.is_empty(), "{} has no wrong answer", j.name);
        bad
    });
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn what_an_edit_starts_from_builds_and_does_not_pass_as_it_is() {
    for j in JOBS.iter().filter(|j| !j.from.is_empty()) {
        let marks = score(j, j.from);
        assert!(marks[0].name != "it builds", "{}: {}", j.name, marks[0].got);
        assert!(marks.iter().any(|m| !m.ok), "{} is done already", j.name);
    }
}

#[test]
#[ignore = "uses the person's own Claude or Codex plan"]
fn the_agent_sits_the_exam() {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let asked = Some(var("TESSEL_EXAM")).filter(|s| !s.trim().is_empty());
    let asked = asked.unwrap_or(USUAL.into());
    let picked: Vec<&Job> = asked
        .split(',')
        .map(|n| {
            let found = JOBS.iter().find(|j| j.name == n.trim());
            found.unwrap_or_else(|| panic!("there is no job called {n:?}"))
        })
        .collect();
    assert!(picked.len() <= MOST, "{MOST} jobs at most at a time");
    let when = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let dir = std::env::current_dir()
        .unwrap()
        .join(format!("out/exam/{when}"));
    std::fs::create_dir_all(&dir).unwrap();
    // They wait on the agent, not on this computer, so they sit side by side.
    let results: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = (picked.iter())
            .map(|j| s.spawn(|| (j.name, sit(j, &dir))))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let (mut full, mut sum) = (0, 0.0);
    for (name, (marks, seconds)) in &results {
        let ok = marks.iter().filter(|m| m.ok).count();
        full += usize::from(ok == marks.len());
        sum += ok as f64 / marks.len() as f64;
        println!(
            "{name}: {ok} of {} marks, {seconds:.0} s\n{}",
            marks.len(),
            told(marks)
        );
    }
    println!(
        "{full} of {} jobs fully right, {:.0}% of the marks on average. Kept in {}",
        results.len(),
        100.0 * sum / results.len() as f64,
        dir.display()
    );
    let kept = serde_json::json!(results);
    std::fs::write(dir.join("scores.json"), kept.to_string()).unwrap();
    // The scores are the result, whatever they are: a low one is no failure
    // of this test.
}

/// One job, done by the agent in a process of its own.
fn sit(job: &Job, dir: &std::path::Path) -> (Vec<Mark>, f64) {
    let file = |end: &str| dir.join(format!("{}.{end}", job.name.replace(' ', "_")));
    let (out, log) = (file("rhai"), std::fs::File::create(file("log")).unwrap());
    let mut c = Command::new(env!("CARGO_BIN_EXE_tessel"));
    c.arg("make").arg(job.ask).arg(&out);
    if !job.from.is_empty() {
        let from = file("from.rhai");
        std::fs::write(&from, job.from).unwrap();
        c.arg("--from").arg(from);
    }
    for (flag, name) in [
        ("--with", "TESSEL_EXAM_WITH"),
        ("--model", "TESSEL_EXAM_MODEL"),
        ("--effort", "TESSEL_EXAM_EFFORT"),
    ] {
        if let Ok(v) = std::env::var(name) {
            c.arg(flag).arg(v);
        }
    }
    let began = Instant::now();
    let mut child = c
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .spawn()
        .unwrap();
    let ended = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if began.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let seconds = began.elapsed().as_secs_f64();
    let marks = match std::fs::read_to_string(&out) {
        Ok(s) => score(job, &s),
        Err(_) => vec![Mark {
            name: "it left a model".into(),
            ok: false,
            got: if ended {
                "nothing; see its log".into()
            } else {
                "it ran out of time".into()
            },
            want: "a script".into(),
        }],
    };
    (marks, seconds)
}
