//! What happens when the program that reads STEP solids dies or hangs.
#![cfg(all(feature = "exact", unix))]
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tessel::brep::read::use_program;
use tessel::import::{CANCELLED, Options, read_bytes};
use tessel::script::build_simple;

#[test]
fn a_helper_that_dies_costs_the_part_and_one_that_hangs_can_be_cancelled() {
    let dir = std::env::temp_dir().join(format!("tessel-helper-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (program, hang) = (dir.join("helper.sh"), dir.join("hang"));
    let script = format!(
        "#!/bin/sh\n[ -e '{}' ] && exec sleep 100\nexit 1\n",
        hang.display()
    );
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    use_program(program);
    let data = tessel::step::step(&build_simple("box(1, 2, 3)").unwrap().parts, "a");
    let cancel = AtomicBool::new(false);
    let go = || read_bytes("a", &data, &Options::default(), &cancel, &|_| {});
    let e = go().err().unwrap();
    assert!(e.contains("crashed"), "{e}");

    std::fs::write(&hang, "").unwrap();
    let took = std::thread::scope(|s| {
        let job = s.spawn(go);
        std::thread::sleep(Duration::from_millis(500));
        assert!(!job.is_finished(), "it should be waiting");
        let at = Instant::now();
        cancel.store(true, Relaxed);
        assert_eq!(job.join().unwrap().err().unwrap(), CANCELLED);
        at.elapsed()
    });
    assert!(took < Duration::from_secs(2), "it took {took:?} to stop");
    std::fs::remove_dir_all(&dir).unwrap();
}
