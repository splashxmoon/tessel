//! AI agents that design alongside the person. They run through the Claude
//! Code or Codex program already signed in on this computer, so there is no
//! API key to store. An agent can only answer with text: Tessel builds the
//! model, checks it, and shows the agent the result, until it is right.
use crate::script::LANGUAGE;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_TURNS: usize = 12;
const REPLY_LIMIT: Duration = Duration::from_secs(600);

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Account {
    pub id: String,
    /// "claude" or "codex"
    pub tool: String,
    pub label: String,
    /// Where that sign-in is kept; empty for the usual place.
    pub dir: String,
    pub ready: bool,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum Who {
    You,
    Designer,
    Reviewer,
}

pub enum Event {
    Status(String),
    Say(Who, String),
    /// A step began: id, name, one-line summary, what went in.
    Step(usize, &'static str, String, String),
    /// It ended: id, worked, one-line summary, what came out.
    StepDone(usize, bool, String, String),
    /// The answer so far, while it is being written.
    Typing(String),
    /// A block being written: its kind, and what there is of it.
    Live(&'static str, String),
    /// A new working model for the person to see.
    Script(String),
}

/// What the app lets an agent do.
pub trait Workshop: Sync {
    /// Build and check a script; also writes a picture of it to `picture`.
    fn build(&self, script: &str, picture: &Path) -> Result<String, String>;
    /// Put the last built model in the wind tunnel.
    fn flow(&self, settings: &str) -> Result<String, String>;
    /// Run commands in the drawing window; also saves a picture of it.
    fn draw(&self, _commands: &str, _picture: &Path) -> Result<String, String> {
        Err("There is no drawing window here.".into())
    }
}

pub struct Job<'a> {
    pub account: &'a Account,
    /// Empty for the account's own default.
    pub model: &'a str,
    pub request: &'a str,
    pub script: &'a str,
    /// The drawing in words, when the request is about a drawing.
    pub drawing: Option<&'a str>,
    /// Earlier turns of this chat.
    pub history: &'a [(Who, String)],
    /// Have a second agent, with fresh eyes, review the result.
    pub review: bool,
    pub cancel: &'a AtomicBool,
}

fn find(tool: &str) -> Option<PathBuf> {
    // Apps opened from the Finder do not get the shell's PATH.
    let home = PathBuf::from(std::env::var_os("HOME").or(std::env::var_os("USERPROFILE"))?);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let extra = [
        home.join(".local/bin"),
        home.join(".claude/local"),
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
        home.join(".npm-global/bin"),
        home.join("AppData/Roaming/npm"),
    ];
    std::env::split_paths(&path)
        .chain(extra)
        .flat_map(|d| {
            [
                d.join(tool),
                d.join(format!("{tool}.exe")),
                d.join(format!("{tool}.cmd")),
            ]
        })
        .find(|p| p.is_file())
}

fn command(tool: &str, dir: &str) -> Option<Command> {
    let bin = find(tool)?;
    let mut c = Command::new(&bin);
    // A clean start: nothing inherited from a session Tessel was opened in.
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().into_owned();
        if k.starts_with("CLAUDE") || k.starts_with("ANTHROPIC") {
            c.env_remove(k);
        }
    }
    let mut paths = vec![
        bin.parent()?.to_path_buf(),
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
    ];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    c.env("PATH", std::env::join_paths(paths).ok()?);
    if tool == "claude" && !dir.is_empty() {
        c.env("CLAUDE_CONFIG_DIR", dir);
    }
    Some(c)
}

/// The sign-ins on this computer that Tessel can work with.
pub fn accounts() -> Vec<Account> {
    let mut dirs = vec![("Claude".to_string(), String::new())];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let mut more: Vec<_> = std::fs::read_dir(home.join(".friday/accounts/claude"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| {
                (
                    format!("Claude · {}", e.file_name().to_string_lossy()),
                    e.path().to_string_lossy().into_owned(),
                )
            })
            .collect();
        more.sort();
        dirs.extend(more);
    }
    let mut jobs: Vec<(String, String, String)> = dirs
        .into_iter()
        .map(|(l, d)| ("claude".into(), l, d))
        .collect();
    jobs.push(("codex".into(), "Codex".into(), String::new()));
    std::thread::scope(|s| {
        let all: Vec<_> = jobs
            .into_iter()
            .map(|(tool, label, dir)| {
                s.spawn(move || {
                    let (ready, detail) = signed_in(&tool, &dir);
                    Account {
                        id: format!("{tool}:{dir}"),
                        tool,
                        label,
                        dir,
                        ready,
                        detail,
                    }
                })
            })
            .collect();
        all.into_iter().filter_map(|t| t.join().ok()).collect()
    })
}

fn signed_in(tool: &str, dir: &str) -> (bool, String) {
    let Some(mut c) = command(tool, dir) else {
        return (
            false,
            format!(
                "{} is not installed",
                if tool == "claude" {
                    "Claude Code"
                } else {
                    "Codex"
                }
            ),
        );
    };
    let args: &[&str] = if tool == "claude" {
        &["auth", "status"]
    } else {
        &["login", "status"]
    };
    let Ok(o) = c.args(args).stdin(Stdio::null()).output() else {
        return (false, "could not be started".into());
    };
    if tool == "codex" {
        return if o.status.success() {
            (true, "Signed in".into())
        } else {
            (false, "Not signed in".into())
        };
    }
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
    if v["loggedIn"] != true {
        return (false, "Not signed in".into());
    }
    let plan = v["subscriptionType"].as_str().unwrap_or("");
    let email = v["email"].as_str().unwrap_or("Signed in");
    (
        true,
        if plan.is_empty() {
            email.into()
        } else {
            format!("{email} · {plan} plan")
        },
    )
}

/// Open the tool's own sign-in in a terminal: Tessel never sees the password.
pub fn sign_in(tool: &str, dir: &str) -> Result<(), String> {
    let bin = find(tool).ok_or_else(|| match tool {
        "claude" => "Install Claude Code first: https://claude.com/claude-code".to_string(),
        _ => "Install Codex first: https://developers.openai.com/codex".to_string(),
    })?;
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let env = if tool == "claude" && !dir.is_empty() {
        format!("CLAUDE_CONFIG_DIR={} ", quote(dir))
    } else {
        String::new()
    };
    let login = if tool == "claude" {
        "auth login"
    } else {
        "login"
    };
    let line = format!("{env}{} {login}", quote(&bin.to_string_lossy()));
    if !cfg!(target_os = "macos") {
        return Err(format!(
            "Run this in a terminal, then press Check again: {line}"
        ));
    }
    let file = std::env::temp_dir().join("tessel-sign-in.command");
    std::fs::write(
        &file,
        format!(
            "#!/bin/sh\n{line}\necho\necho 'You can close this window and go back to Tessel.'\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700));
    }
    Command::new("open")
        .arg(&file)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Claude's answer as it comes in, one JSON line at a time.
#[derive(Default)]
struct Reply {
    text: String,
    /// The finished answer, and whether it is one.
    end: Option<(String, bool)>,
    /// The last line that was something else, in case it explains a failure.
    other: String,
}
impl Reply {
    /// True when there is more of the answer to show.
    fn take(&mut self, line: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            self.other = line.into();
            return false;
        };
        if v["type"] == "result" {
            let ok = v["is_error"] != true;
            self.end = v["result"].as_str().map(|r| (r.into(), ok));
        }
        let e = &v["event"];
        if e["type"] == "message_start" {
            self.text.clear();
        }
        match e["delta"]["text"].as_str() {
            Some(t) if e["type"] == "content_block_delta" => {
                self.text.push_str(t);
                true
            }
            _ => false,
        }
    }
}

/// Split an unfinished answer into its words and the block being written.
fn writing(text: &str) -> (&str, Option<(&'static str, &str)>) {
    for kind in ["rhai", "draft", "flow"] {
        if let Some(at) = text.find(&format!("```{kind}\n")) {
            let body = &text[at + kind.len() + 4..];
            let body = &body[..body.find("\n```").unwrap_or(body.len())];
            return (text[..at].trim(), Some((kind, body)));
        }
    }
    // A fence that has only begun is not something to read.
    (
        text[..text.find("```").unwrap_or(text.len())]
            .trim_end_matches('`')
            .trim(),
        None,
    )
}

/// One question to the model, and its answer.
fn ask(
    job: &Job,
    system: &str,
    prompt: &str,
    dir: &Path,
    picture: Option<&Path>,
    hear: &dyn Fn(&str),
) -> Result<String, String> {
    let tool = job.account.tool.as_str();
    let name = if tool == "claude" { "Claude" } else { "Codex" };
    let mut c = command(tool, &job.account.dir)
        .ok_or(format!("{name} is not installed on this computer."))?;
    let answer = dir.join("answer.txt");
    let _ = std::fs::remove_file(&answer);
    let mut text = String::new();
    if tool == "claude" {
        // Read alone, and only inside the scratch folder, to look at pictures.
        c.args([
            "-p",
            "--restricted",
            "--strict-mcp-config",
            "--tools",
            "Read",
            "--no-session-persistence",
        ]);
        c.args([
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
        ]);
        c.args(["--system-prompt", system]);
        if !job.model.is_empty() {
            c.args(["--model", job.model]);
        }
    } else {
        text.push_str(system);
        text.push_str("\n\n---\n\n");
        c.args([
            "exec",
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "--ephemeral",
            "-o",
        ])
        .arg(&answer);
        if !job.model.is_empty() {
            c.args(["-m", job.model]);
        }
        if let Some(p) = picture {
            c.arg("-i").arg(p);
        }
        c.arg("-");
    }
    text.push_str(prompt);
    let mut child = c
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name} could not be started: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    let write = std::thread::spawn(move || {
        let _ = stdin.write_all(text.as_bytes());
    });
    let (out, mut errs) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let (say, lines) = std::sync::mpsc::channel::<String>();
    let read = std::thread::spawn(move || {
        for l in std::io::BufReader::new(out)
            .split(b'\n')
            .map_while(Result::ok)
        {
            if say.send(String::from_utf8_lossy(&l).into_owned()).is_err() {
                break;
            }
        }
    });
    let read_err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = errs.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let mut said = Reply::default();
    let status = loop {
        // Whatever came since the last look, told once.
        let mut fresh = false;
        let mut next = lines.recv_timeout(Duration::from_millis(60)).ok();
        while let Some(l) = next {
            fresh |= said.take(&l);
            next = lines.try_recv().ok();
        }
        if fresh {
            hear(&said.text);
        }
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        let stop = job.cancel.load(Ordering::Relaxed);
        if stop || start.elapsed() > REPLY_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if stop {
                "Stopped.".into()
            } else {
                format!("{name} took more than ten minutes to answer.")
            });
        }
    };
    let _ = (write.join(), read.join());
    lines.try_iter().for_each(|l| {
        said.take(&l);
    });
    let errs = read_err.join().unwrap_or_default();
    let fail = |why: &str| {
        let why = why.trim();
        let why: String = why
            .chars()
            .skip(why.chars().count().saturating_sub(400))
            .collect();
        Err(format!("{name} could not answer. {why}"))
    };
    if tool == "claude" {
        return match said.end {
            Some((r, true)) => Ok(r),
            Some((r, false)) => fail(&r),
            None => fail(if errs.trim().is_empty() {
                &said.other
            } else {
                &errs
            }),
        };
    }
    match std::fs::read_to_string(&answer) {
        Ok(a) if status.success() && !a.trim().is_empty() => Ok(a),
        _ => fail(&errs),
    }
}

/// The last fenced block of a kind, and the text around it.
fn fenced(reply: &str, kind: &str) -> Option<(String, String)> {
    let open = format!("```{kind}");
    let at = reply.rfind(&open)?;
    let body = &reply[at + open.len()..];
    let body = &body[body.find('\n')? + 1..];
    let end = body
        .find("\n```")
        .unwrap_or(body.trim_end_matches('`').len());
    Some((body[..end].to_string(), reply[..at].trim().to_string()))
}

fn designer() -> String {
    format!(
        "You are the design engineer inside Tessel, a desktop app for CAD, 3D printing and airflow. You model by writing scripts in Tessel's modelling language, described below. The person sees the model update live and can move its parameter sliders.

How to answer. Each reply does exactly one of these:
1. Build: one or two plain sentences on what you are doing, then the COMPLETE script in a ```rhai block. Tessel builds it and answers with its size, a printability check and a picture, or with the error.
2. Test airflow on the last model that built: one sentence, then a ```flow block with JSON such as {{\"direction\": \"+x\", \"speed\": 20, \"fluid\": \"air\", \"ground\": false}}. direction is where the air goes: +x, -x, +y, -y, +z, -z. speed is in m/s; fluid is air or water. It takes from seconds to a minute. Use it when shape and airflow matter to the request.
3. Finish: plain text without any block. Say what you made, the sizes that matter, how to print it, and anything the person should check. At most six short sentences.

Working rules:
- After every successful build look at the picture (three-quarter, front, right and top views on one sheet) and compare it with the request before finishing. Fix what is wrong: floating pieces, wrong proportions, holes that miss, parts that collide.
- Design to print: flat base on z = 0, walls 1.2 mm or more, overhangs under 45 degrees where you can, 0.2 to 0.3 mm of clearance for parts that fit together, holes 0.2 mm oversize.
- Give the 2 to 7 dimensions a person would want to change a param() with sensible limits, and derive the rest from them so the model stays sound across the whole range.
- Keep real-world dimensions true. If you rely on a size you are not sure of, say so when you finish.
- Give parts of an assembly their own part() name and colour. Lay separate printed parts next to each other, not overlapping.
- Keep what works in an existing script when asked for a change. Comment briefly.
- If a request is only a question, answer it without a block.
- Never claim strength, safety or certification you have not been shown. Airflow figures are estimates.

THE MODELLING LANGUAGE
{LANGUAGE}"
    )
}

const REVIEWER: &str = "You review a colleague's CAD model before it is printed. You get the request, the script, a printability check and a picture (three-quarter, front, right and top views). Look at the picture. Judge only what matters: does it do what was asked, will the pieces fit and hold together, will it print, are the dimensions right. Do not ask for polish, comments or extra features. If it is sound, answer with the single word APPROVED. Otherwise list at most four concrete problems, one line each, most serious first, each with the fix.";

/// Drawing works with the same typed commands a person uses.
const DRAFTER: &str = "You are the drafter inside Tessel, a desktop app for CAD. You draw in 2D by typing the drawing window's commands, which follow AutoCAD's. Millimetres, degrees counted anticlockwise from +x, y up.

How to answer. Each reply does exactly one of these:
1. Draw: one or two plain sentences, then the commands in a ```draft block, one command per line. Tessel runs them on the drawing as it is now and answers with the objects and a picture. If any line fails, none of the block is kept: send it again, corrected.
2. Finish: plain text without a block. Say what you drew, the sizes that matter and anything to check. At most five short sentences.

Writing commands. Spaces separate answers. A lone ; is Enter: it ends point lists and selections and accepts a default. Points are 10,20, or @10,5 from the last point, or @10<45 for distance and angle. Never put a space inside a point. Where an object must be picked, give a point ON its line, not in its middle.
  L p1 p2 p3 ... ;            lines. End with C instead of ; to close
  PL p1 p2 ... ;              polyline. A switches to arcs, L back to lines, C closes
  REC p1 p2                   REC F r p1 p2 rounds the corners
  C centre radius             C centre D diameter
  A p1 p2 p3                  arc through three points
  POL sides centre I radius   EL centre end_of_axis half_other_axis      SPL p1 p2 ... ;
  H p ;                       hatch the closed area around p. H P ANSI37 p ; picks a pattern: SOLID ANSI31 ANSI32 ANSI37 LINE NET HONEY DASH DOTS
  T point height angle words to the end of the line
  LE arrow_tip p2 p3          then the note alone on the next line
  DLI p1 p2 place             horizontal or vertical size; DAL is along the slope
  DDI on_circle place         diameter; DRA radius; DAN on_line1 on_line2 place
  LA name                     makes the layer if needed and draws on it. Ready made: 0, Hidden (dashed), Center (centre lines), Dimensions, Hatch
Changing objects: SELECTION is points on objects, ALL, LAST, W:x1,y1:x2,y2 (wholly inside) or C:x1,y1:x2,y2 (touching), then ;
  M SELECTION ; from to       CO SELECTION ; from to1 to2 ... ;           E SELECTION ;
  RO SELECTION ; centre angle SC SELECTION ; centre factor                MI SELECTION ; p1 p2 N
  ARP SELECTION ; centre count 360      AR SELECTION ; columns rows column_gap row_gap (leave out the gap of a single row or column)
  O distance on_object side ;           TR piece1 piece2 ... ;             EX near_end ... ;
  F R radius on_line1 on_line2          CHA D d1 d2 on_line1 on_line2      J SELECTION ;     X SELECTION ;
  AA inside_point                       tells the area, DI p1 p2 the distance

Working rules:
- True size, sensible position near 0,0. Outlines on layer 0 as closed shapes. Centre lines on Center, hidden edges on Hidden.
- Dimension what someone needs to make it, outside the outline, first row about 10 mm away, without overlaps. Text and dimensions are 3.5 mm high; on large drawings place dimensions further out and write larger text.
- Look at the picture before finishing. Fix overlaps, gaps and missed holes.
- Keep what is already drawn unless asked to change it. If the request is only a question, answer it without a block.";

fn look(tool: &str, picture: &Path) -> String {
    if tool == "claude" {
        format!(
            "The picture is in the file {}. Open it with the Read tool before you answer.",
            picture.display()
        )
    } else {
        "The picture is attached.".into()
    }
}

/// Run a request to its end. Returns the closing message.
pub fn run(job: &Job, shop: &dyn Workshop, tell: &dyn Fn(Event)) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!(
        "tessel-agent-{}-{:x}",
        std::process::id(),
        rand_id()
    ));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let r = work(job, shop, tell, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn rand_id() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

fn work(
    job: &Job,
    shop: &dyn Workshop,
    tell: &dyn Fn(Event),
    dir: &Path,
) -> Result<String, String> {
    let system = if job.drawing.is_some() {
        DRAFTER.to_string()
    } else {
        designer()
    };
    let mut talk = String::new();
    if !job.history.is_empty() {
        talk.push_str("EARLIER IN THIS CHAT\n");
        for (who, text) in job.history.iter().rev().take(12).rev() {
            let short: String = text.chars().take(1200).collect();
            talk.push_str(&format!("{who:?}: {short}\n"));
        }
        talk.push('\n');
    }
    if let Some(d) = job.drawing {
        talk.push_str(&format!("THE DRAWING NOW\n{d}\n\n"));
    } else if !job.script.trim().is_empty() {
        talk.push_str(&format!(
            "THE SCRIPT IN THE EDITOR NOW\n```rhai\n{}\n```\n\n",
            job.script
        ));
    }
    talk.push_str(&format!("REQUEST\n{}\n", job.request));
    let mut good: Option<(String, String, PathBuf)> = None; // script, report, picture
    let mut picture: Option<PathBuf> = None;
    let mut reviews = 0;
    let mut step = 0;
    for turn in 0..MAX_TURNS {
        tell(Event::Status(
            if turn == 0 {
                "Thinking it through"
            } else {
                "Looking at the result"
            }
            .into(),
        ));
        let prompt = if turn + 2 >= MAX_TURNS {
            format!("{talk}\n(You are almost out of turns: finish now with plain text.)")
        } else {
            talk.clone()
        };
        let reply = ask(job, &system, &prompt, dir, picture.as_deref(), &|text| {
            let (said, block) = writing(text);
            tell(Event::Typing(said.into()));
            if let Some((kind, body)) = block {
                tell(Event::Live(kind, body.into()));
            }
        })?;
        // Codex answers all at once; its script still plays step by step.
        if let (_, Some((kind, body))) = writing(&reply) {
            // Now it is whole, so its last line counts too.
            let open = kind == "rhai" && !body.trim_end().ends_with(';');
            let end = if open { "\n;" } else { "" };
            tell(Event::Live(kind, format!("{body}{end}")));
        }
        talk.push_str(&format!("\nYOU\n{}\n", reply.trim()));
        step += 1;
        if let (Some(_), Some((script, said))) = (job.drawing, fenced(&reply, "draft")) {
            if !said.is_empty() {
                tell(Event::Say(Who::Designer, said));
            }
            tell(Event::Step(
                step,
                "Draw",
                format!(
                    "{} commands",
                    script.lines().filter(|l| !l.trim().is_empty()).count()
                ),
                script.clone(),
            ));
            let file = dir.join(format!("view-{turn}.png"));
            match shop.draw(&script, &file) {
                Ok(report) => {
                    let first = report
                        .lines()
                        .find(|l| l.contains(" objects, from "))
                        .unwrap_or("Drawn");
                    tell(Event::StepDone(
                        step,
                        true,
                        first.split(',').next().unwrap_or("Drawn").to_string(),
                        report.clone(),
                    ));
                    talk.push_str(&format!(
                        "\nTESSEL\nDrawn.\n{report}\n{}\n",
                        look(&job.account.tool, &file)
                    ));
                    picture = Some(file);
                }
                Err(e) => {
                    tell(Event::StepDone(step, false, "Not drawn".into(), e.clone()));
                    talk.push_str(&format!("\nTESSEL\nNothing in that block was kept. {e}\n"));
                }
            }
            if job.cancel.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            continue;
        }
        if let Some((script, said)) = fenced(&reply, "rhai") {
            if !said.is_empty() {
                tell(Event::Say(Who::Designer, said));
            }
            tell(Event::Step(
                step,
                "Build",
                format!("{} lines", script.lines().count()),
                script.clone(),
            ));
            let file = dir.join(format!("view-{turn}.png"));
            match shop.build(&script, &file) {
                Ok(report) => {
                    let first = report.lines().next().unwrap_or("Built").to_string();
                    tell(Event::StepDone(step, true, first, report.clone()));
                    tell(Event::Script(script.clone()));
                    talk.push_str(&format!(
                        "\nTESSEL\nIt built.\n{report}\n{}\n",
                        look(&job.account.tool, &file)
                    ));
                    picture = Some(file.clone());
                    good = Some((script, report, file));
                }
                Err(e) => {
                    tell(Event::StepDone(
                        step,
                        false,
                        "It did not build".into(),
                        e.clone(),
                    ));
                    talk.push_str(&format!(
                        "\nTESSEL\nIt did not build: {e}\nSend the whole corrected script.\n"
                    ));
                }
            }
            continue;
        }
        if let Some((settings, said)) = fenced(&reply, "flow") {
            if !said.is_empty() {
                tell(Event::Say(Who::Designer, said));
            }
            tell(Event::Step(
                step,
                "Airflow",
                "In the wind tunnel".into(),
                settings.clone(),
            ));
            tell(Event::Status("Running the wind tunnel".into()));
            let r = shop.flow(&settings);
            let (ok, text) = match r {
                Ok(t) => (true, t),
                Err(t) => (false, t),
            };
            let first = text.lines().next().unwrap_or("").to_string();
            tell(Event::StepDone(step, ok, first, text.clone()));
            talk.push_str(&format!("\nTESSEL\nWind tunnel: {text}\n"));
            if job.cancel.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            continue;
        }
        // Finished. A second agent checks new models, at most twice.
        if let (true, Some((script, report, file)), true) = (job.review, &good, reviews < 2) {
            reviews += 1;
            tell(Event::Status("A second agent is reviewing it".into()));
            let q = format!(
                "REQUEST\n{}\n\nSCRIPT\n```rhai\n{script}\n```\n\nCHECK\n{report}\n\nTHE DESIGNER SAYS\n{}\n\n{}",
                job.request,
                reply.trim(),
                look(&job.account.tool, file)
            );
            let verdict = ask(job, REVIEWER, &q, dir, Some(file), &|_| {})?;
            if !verdict.trim().starts_with("APPROVED") {
                tell(Event::Say(Who::Reviewer, verdict.trim().to_string()));
                talk.push_str(&format!("\nREVIEWER\n{}\nFix what is right in this, or finish and say why it is fine as it is.\n", verdict.trim()));
                good = None; // review again only if it changes
                continue;
            }
            tell(Event::Say(
                Who::Reviewer,
                "Approved. It matches the request and should print.".into(),
            ));
        }
        return Ok(reply.trim().to_string());
    }
    Err("The agent used all its turns without finishing. The last model that built is in the editor; ask it to carry on.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_an_answer_while_it_is_written() {
        let mut r = Reply::default();
        let delta = |t: &str| {
            json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": t}}}).to_string()
        };
        assert!(!r.take("not json"));
        assert!(r.take(&delta("looking at it")));
        r.take(r#"{"type":"stream_event","event":{"type":"message_start"}}"#);
        r.take(&delta("A box.\n``"));
        assert_eq!(writing(&r.text), ("A box.", None));
        r.take(&delta("`rhai\nlet a = box(1"));
        assert_eq!(
            writing(&r.text),
            ("A box.", Some(("rhai", "let a = box(1")))
        );
        r.take(&delta(", 2, 3);\n```\n"));
        assert_eq!(writing(&r.text).1, Some(("rhai", "let a = box(1, 2, 3);")));
        r.take(r#"{"type":"result","is_error":false,"result":"done"}"#);
        assert_eq!(r.end, Some(("done".into(), true)));
    }

    #[test]
    fn finds_the_script_in_a_reply() {
        let (s, said) = fenced("I add a hole.\n```rhai\nbox(1, 2, 3)\n```\n", "rhai").unwrap();
        assert_eq!(
            (s.as_str(), said.as_str()),
            ("box(1, 2, 3)", "I add a hole.")
        );
        assert!(fenced("All done.", "rhai").is_none());
    }
}
