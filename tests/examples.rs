//! The models people open first: each one builds, says what it must do, and does it.
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::api::EXAMPLES;
use tessel::goals::{self, Checks, Standing};
use tessel::script::build_simple;

/// Real jobs that carry goals of their own.
const JOBS: [&str; 8] = [
    "Shelf bracket",
    "Headphone hook",
    "Raspberry Pi case",
    "Drawer bin",
    "Vacuum hose adapter",
    "Bike light clamp",
    "LED heat sink",
    "Crank press",
];

fn source(name: &str) -> &'static str {
    EXAMPLES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no example is called {name}"))
        .1
}

#[test]
fn every_job_meets_its_own_goals() {
    for name in JOBS {
        let m = Arc::new(build_simple(source(name)).unwrap_or_else(|e| panic!("{name}: {e}")));
        let (c, stop) = (Checks::default(), Arc::new(AtomicBool::new(false)));
        *c.stop.lock().unwrap() = stop.clone();
        c.run(&m, "PLA", None, &stop)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let l = c.list(&m, "PLA");
        println!("{name}\n{}", goals::told(&l, true));
        assert!(l.len() >= 2, "{name} says too little about what it must do");
        for v in &l {
            assert_eq!(v.state, Standing::Pass, "{name}: {}. {}", v.title, v.why);
        }
    }
}

/// A slider that breaks the model is a bad first lesson, so each size is tried at both of its ends.
#[test]
fn every_job_builds_at_the_ends_of_its_sliders() {
    let mut broken = vec![];
    for name in JOBS {
        let src = source(name);
        let params = build_simple(src).unwrap().params;
        for p in &params {
            for v in [p.min, p.max] {
                let set = std::collections::HashMap::from([(p.name.clone(), v)]);
                let stop = Arc::new(AtomicBool::new(false));
                if let Err(e) = tessel::script::build_upto(src, None, &set, stop) {
                    broken.push(format!("{name}, {} = {v}: {e}", p.name));
                }
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// A cut made after a pin was put on takes the pin off again and leaves a sliver in the air.
#[test]
fn no_example_falls_apart() {
    let mut apart = vec![];
    for (name, src) in EXAMPLES {
        let m = build_simple(src).unwrap_or_else(|e| panic!("{name}: {e}"));
        let f = tessel::inspect::facts(&m);
        for p in f.parts.iter().filter(|p| p.loose.len() > 1) {
            apart.push(format!("{name}: {} is in {} pieces", p.name, p.loose.len()));
        }
    }
    assert!(apart.is_empty(), "{}", apart.join("\n"));
}
