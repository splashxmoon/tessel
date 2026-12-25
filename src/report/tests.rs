use super::*;
use crate::api::{App, Secrets};
use std::io::Read;

fn app(name: &str) -> (Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("tessel-report-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let a = App::new(
        dir.clone(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    );
    (a, dir)
}
/// The words on the pages of a PDF, page after page, as far as they are
/// written in one go; and that every object is where its table says.
fn read(pdf: &[u8]) -> Vec<String> {
    let find = |from: usize, what: &[u8]| {
        (pdf[from..].windows(what.len()))
            .position(|w| w == what)
            .map(|i| from + i)
    };
    let tail = String::from_utf8_lossy(&pdf[pdf.len() - 60..]).to_string();
    let table: usize = (tail.split("startxref\n").nth(1).unwrap())
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let text = String::from_utf8_lossy(&pdf[table..]).to_string();
    for (i, l) in text
        .lines()
        .skip(3)
        .take_while(|l| l.ends_with(" n "))
        .enumerate()
    {
        let at: usize = l[..10].parse().unwrap();
        assert!(pdf[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = find(at, b"<< /Filter /FlateDecode /Length") {
        let from = find(i, b"stream\n").unwrap() + 7;
        at = find(from, b"\nendstream").unwrap();
        let mut s = Vec::new();
        flate2::read::ZlibDecoder::new(&pdf[from..at])
            .read_to_end(&mut s)
            .unwrap();
        out.push(s.iter().map(|c| *c as char).collect());
    }
    out
}
fn wait(a: &Arc<App>, until: impl Fn(&Value) -> bool) {
    for _ in 0..1200 {
        if until(&a.call("poll", &json!({"chat": 0})).unwrap()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("it did not end");
}

const BAR: &str = r#"let long = param("long", 60.0, 40.0, 90.0);
part("bar", box(long, 10, 10)); made_of("bar", "6061");
let held = #{ part: "bar", detail: "quick", holds: [#{ Box: #{ lo: [-long / 2 - 1, -6, -1], hi: [-long / 2, 6, 11] } }],
  loads: [#{ Force: #{ at: [long / 2, 0, 5], newtons: [0, 0, -100], spread_mm: 4 } }] };
goal("Holds 10 kg", "safety >= 2", held); goal("weight < 10 g"); goal("size <= 100 x 100 x 100 mm");"#;

#[test]
fn a_report_tells_what_was_tested_what_was_not_and_how_to_do_it_again() {
    let (a, dir) = app("whole");
    a.call("build", &json!({"script": BAR})).unwrap();
    let ask = json!({"detail": "quick", "holds": [{"Box": {"lo": [-31, -6, -1], "hi": [-30, 6, 11]}}],
        "loads": [{"Force": {"at": [30, 0, 5], "newtons": [0, 0, -100], "spread_mm": 4}}]});
    a.call("stress", &json!({"settings": ask, "material": "PLA"}))
        .unwrap();
    wait(&a, |p| p["stress"]["running"] == false);
    let paper = json!({"title": "Bracket <3> für Zoë", "to": "A. Customer", "notes": "First try.", "when": "24 December 2026", "inches": true});
    let with = |extra: Value| {
        let mut v = json!({"script": BAR, "material": "PLA", "paper": paper});
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    };
    let page = a.call("report_page", &with(json!({}))).unwrap();
    assert_eq!(page["lost"], false);
    let page = page["html"].as_str().unwrap();
    for s in [
        "Bracket &lt;3&gt; für Zoë",
        "A. Customer",
        "24 December 2026",
        // 6 cm3 at 2.7.
        "16.2 g",
        "(2.362 x 0.394 x 0.394 in)",
        "Not met",
        "Not checked",
        "Highest stress (von Mises)",
        "Stress on the surface",
        "cells of",
        "Never run on this design: movement, engine, heat,",
        "Taken for granted",
        "6061-T6 aluminium",
        "MIL-HDBK-5J",
        "param(&quot;long&quot;",
        "&quot;spread_mm&quot;",
        "Download design.rhai",
        &mark(BAR),
    ] {
        assert!(page.contains(s), "{s}");
    }
    // Nothing is fetched from anywhere.
    assert!(!page.contains("src=\"http") && !page.contains("<script"));
    let to = dir.join("bar.pdf");
    a.call("report_save", &with(json!({"kind": "pdf", "path": to})))
        .unwrap();
    let pages = read(&std::fs::read(&to).unwrap());
    let all = pages.concat();
    assert!(pages.len() > 2 && all.contains(&format!("(1 of {})", pages.len())));
    for s in [
        "Bracket <3> f\u{fc}r Zo\u{eb}",
        "In short",
        "Highest stress",
        "To run it again",
    ] {
        assert!(all.contains(s), "{s}");
    }

    // A test that was run for a goal is told as fully as one run by hand.
    a.call("goals_run", &json!({"material": "PLA"})).unwrap();
    wait(&a, |p| p["goals"]["running"] == false);
    let page = a.call("report_page", &with(json!({}))).unwrap();
    let page = page["html"].as_str().unwrap();
    assert!(page.contains("Run for: Holds 10 kg.") && !page.contains("Not checked"));
    assert_eq!(page.matches("<figcaption>Stress on the surface").count(), 2);

    // Changed since: the old figures are not in it, and it says so.
    let longer = BAR.replace("60.0, 40", "70.0, 40");
    a.call("build", &json!({"script": longer})).unwrap();
    let page = a
        .call("report_page", &with(json!({"script": longer})))
        .unwrap();
    let page = page["html"].as_str().unwrap();
    assert!(page.contains("Strength: run on an earlier version"));
    assert!(!page.contains("Highest stress (von Mises)"));
    assert!(
        a.call("report_save", &with(json!({"kind": "doc", "path": to})))
            .is_err()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_figure_that_is_withheld_gives_its_reason_and_no_number() {
    let m = Arc::new(crate::script::build_simple("box(10, 10, 10)").unwrap());
    let have = Have {
        model: &m,
        script: "box(10, 10, 10)",
        printing: "PLA",
        goals: Vec::new(),
        tests: vec![Ran {
            kind: "flow".into(),
            running: false,
            fits: true,
            error: None,
            report: json!({"drag_n": 123.456, "cd": 1.05, "lift_n": 7.0, "withheld": ["cd: the drag had not settled"], "notes": []}),
            ask: json!({"speed": 20.0}),
            what: String::new(),
            shown: None,
            goals: Vec::new(),
        }],
    };
    let page = make(&have, &Paper::default()).html();
    assert!(!page.contains("123") && page.contains("The drag had not settled"));
    assert!(page.contains("7 N") && page.contains("no goals written down"));
    // Letters the PDF has no shapes for are owned up to.
    let paper = Paper {
        title: "支架".into(),
        ..Default::default()
    };
    assert!(make(&have, &paper).pdf().1);
    assert_eq!(today().len(), 10);
}

#[test]
fn long_text_breaks_over_lines_and_pages() {
    let m = Arc::new(crate::script::build_simple("box(10, 10, 10)").unwrap());
    let script = format!(
        "box(10, 10, 10) // {}\n{}",
        "x".repeat(4000),
        "// a line\n".repeat(400)
    );
    let have = Have {
        model: &m,
        script: &script,
        printing: "PLA",
        goals: Vec::new(),
        tests: Vec::new(),
    };
    let letter = Paper {
        letter: true,
        ..Default::default()
    };
    let (pdf, _) = make(&have, &letter).pdf();
    let pages = read(&pdf);
    assert!(pages.len() > 6);
    // Nothing is written below the foot or past the right edge.
    for l in pages
        .iter()
        .flat_map(|p| p.lines())
        .filter(|l| l.ends_with("Tj ET"))
    {
        let (head, text) = l.split_once(" Td (").unwrap();
        let at: Vec<f64> = head
            .split(' ')
            .rev()
            .take(2)
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(at[0] > 25.0 && at[0] < 792.0 - 40.0, "{l}");
        if head.contains("/F3") {
            assert!(
                at[1] + (text.len() - 7) as f64 * 0.6 * 7.5 <= 612.0 - 54.0 + 8.0,
                "{l}"
            );
        }
    }
}

#[test]
fn the_settings_stay_short_and_say_the_same() {
    let v = json!({"tests": [{"holds": [{"Box": {"lo": [-21, 5.5, -1], "hi": [21, 6.5, 81]}}],
        "loads": [{"Force": {"at": [0, -50.0, 80], "newtons": [0, 0, -490.5], "spread_mm": 8}}],
        "goals": ["Holds \"50 kg\" [at the end]", "Bends under 1 mm, bracket"]}], "own": []});
    let t = tidy(&v, 0);
    assert_eq!(serde_json::from_str::<Value>(&t).unwrap(), v);
    assert!(
        t.lines().count() < 14 && t.lines().all(|l| l.len() < 100),
        "{t}"
    );
}
