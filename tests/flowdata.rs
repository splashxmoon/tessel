//! What the wind tunnel hands out: one set of figures, probes, the wake, the
//! skin, sweeps and files, checked against flows whose answers are known.
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};
use tessel::cfd::{Field, Report, Settings, run};
use tessel::flowdata::{self as fd, Numbers, Sweep};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} within {by}");
}

fn mesh(src: &str) -> Mesh {
    build_simple(src).unwrap().mesh
}

fn settings(direction: &str) -> Settings {
    Settings {
        direction: direction.into(),
        speed: 10.0,
        fluid: "air".into(),
        cells: 12,
        ground: false,
        passes: 1.0,
    }
}

/// The solver uses every core, so one tunnel at a time.
static ONE: Mutex<()> = Mutex::new(());

/// A real, small run to take the figures from.
fn ball() -> &'static (Report, Field, Settings) {
    static RUN: OnceLock<(Report, Field, Settings)> = OnceLock::new();
    RUN.get_or_init(|| {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let s = settings("+x");
        let (r, f) = run(
            &mesh("sphere(10)"),
            &s,
            &AtomicBool::new(false),
            &|_, _, _| {},
        )
        .unwrap();
        (r, f, s)
    })
}

fn figures() -> Numbers {
    let (r, _, s) = ball();
    fd::numbers(r, s)
}

/// An even stream along +x with a block of body in it, and behind the block
/// a square of air at half speed.
fn made_up() -> Field {
    let dims = [40usize, 20, 20];
    let mut data = vec![[1.0f32, 0.0, 0.0, 0.2]; dims[0] * dims[1] * dims[2]];
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                let inside = |a: usize, b: usize| (a..b).contains(&j) && (a..b).contains(&k);
                let at = (k * dims[1] + j) * dims[0] + i;
                if (10..16).contains(&i) && inside(8, 12) {
                    data[at] = [0.0, 0.0, 0.0, 0.2];
                } else if i >= 16 && inside(6, 14) {
                    data[at] = [0.5, 0.0, 0.0, 0.0];
                } else if i >= 16 {
                    data[at] = [1.0, 0.0, 0.0, 0.0];
                }
            }
        }
    }
    Field {
        origin: [-20.0, -10.0, -10.0],
        cell: 2.0,
        dims,
        data,
    }
}

#[test]
fn one_run_has_one_set_of_figures() {
    let (r, _, s) = ball();
    let n = figures();
    assert_eq!(n.cd, r.cd);
    assert_eq!(n.cl, r.cl);
    near(n.dynamic_pressure_pa, 0.5 * 1.204 * 100.0, 1e-9);
    // The force is the coefficient times dynamic pressure and area.
    let qa = n.dynamic_pressure_pa * r.frontal_area_mm2 * 1e-6;
    near(r.drag_n, r.cd * qa, r.drag_n.abs() * 0.01);
    near(n.cs * qa, r.side_n, 1e-9);
    near(n.lift_over_drag, r.cl / r.cd, 1e-12);
    // A ball 20 mm across: that is its length, and its front is a disc.
    near(n.reference_length_mm, 20.0, 2.5);
    near(n.reference_area_mm2, std::f64::consts::PI * 100.0, 40.0);
    assert!(n.cd > 0.2 && n.cd < 2.0, "cd {}", n.cd);
    let told = fd::describe(r, s);
    assert!(told.contains(&format!("Lift over drag {:.2}", n.lift_over_drag)));
    assert!(told.contains(&format!("pitching moment coefficient {:.3}", n.cm)));
    // The report file carries the same figures.
    let j = fd::report_json(r, s, None, None, None);
    assert_eq!(j["numbers"]["cd"].as_f64(), Some(r.cd));
    assert_eq!(j["report"]["drag_n"].as_f64(), Some(r.drag_n));
    assert_eq!(j["units"]["force"], "N");
    assert_eq!(j["settings"]["speed"].as_f64(), Some(10.0));
}

#[test]
fn another_reference_scales_the_coefficients_and_moves_the_moment() {
    let (r, _, s) = ball();
    let n = figures();
    let twice = fd::based(
        r,
        s,
        2.0 * n.reference_area_mm2,
        n.reference_length_mm,
        n.moment_about_mm,
    );
    near(twice.cd, n.cd / 2.0, 1e-9);
    near(twice.cm, n.cm / 2.0, 1e-9);
    // Taken about a point 10 mm upwind, lift adds its lever to the moment.
    let mut about = n.moment_about_mm;
    about[0] -= 10.0;
    let moved = fd::based(r, s, n.reference_area_mm2, n.reference_length_mm, about);
    near(
        moved.pitch_moment_nmm,
        n.pitch_moment_nmm - 10.0 * r.force_n[2],
        1e-6,
    );
}

#[test]
fn axes_follow_the_wind() {
    let a = fd::axes("+x").unwrap();
    assert_eq!(
        (a.wind, a.lift, a.side),
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
    );
    assert_eq!(a.pitch, [0.0, 1.0, 0.0]);
    let b = fd::axes("-y").unwrap();
    assert_eq!(
        (b.wind, b.lift, b.side),
        ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
    );
    let c = fd::axes("+z").unwrap();
    assert_eq!((c.lift, c.side), ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
    assert!(fd::axes("up").is_none() && fd::axes("+w").is_none());
    // Turning about the pitch axis lifts the end that meets the wind.
    for d in ["+x", "-x", "+y", "-y"] {
        let a = fd::axes(d).unwrap();
        let m = Mesh {
            verts: vec![[
                -10.0 * a.wind[0] as f32,
                -10.0 * a.wind[1] as f32,
                -10.0 * a.wind[2] as f32,
            ]],
            tris: vec![],
        };
        let nose = fd::turned(&m, a.pitch, 10.0, [0.0; 3]).verts[0];
        assert!(nose[2] > 1.0, "{d}: the nose went to {nose:?}");
    }
}

#[test]
fn a_shadow_has_the_area_of_the_shape() {
    near(
        fd::shadow_area(&mesh("sphere(10)"), 0),
        std::f64::consts::PI * 100.0,
        6.0,
    );
    let plate = mesh("box(40, 30, 2)");
    near(fd::shadow_area(&plate, 2), 1200.0, 12.0);
    near(fd::shadow_area(&plate, 0), 60.0, 0.6);
    // Two bodies one behind the other shade the same patch once.
    let two = mesh("box(10, 10, 10) + box(10, 10, 10).move(30, 0, 0)");
    near(fd::shadow_area(&two, 0), 100.0, 1.0);
}

#[test]
fn a_probe_reads_speed_and_pressure_in_real_units() {
    let (f, n) = (made_up(), figures());
    let p = fd::probe(&f, &n, [-15.0, 0.0, 0.0]);
    assert!(p.fluid);
    near(p.speed_m_s as f64, 10.0, 1e-4);
    near(p.velocity_m_s[0] as f64, 10.0, 1e-4);
    near(p.cp as f64, 0.2, 1e-6);
    near(p.pressure_pa as f64, 0.2 * n.dynamic_pressure_pa, 1e-3);
    near(p.total_cp as f64, 1.2, 1e-5);
    // Inside the body and outside the measured space there is nothing to read.
    assert!(!fd::probe(&f, &n, [5.0, 9.0, 9.0]).fluid);
    assert!(!fd::probe(&f, &n, [500.0, 0.0, 0.0]).fluid);
    // A rake across the wake finds the slow air in the middle of it.
    let r = fd::rake(&f, &n, [30.0, 4.0, -9.0], [30.0, 4.0, 65.0], 38);
    assert_eq!(r.len(), 38);
    near(r[37].along_mm as f64, 74.0, 1e-4);
    near(r[0].speed_m_s as f64, 10.0, 1e-4);
    near(r[7].speed_m_s as f64, 5.0, 1e-4);
    assert!(!r[37].fluid);
    let csv = fd::samples_csv(&r);
    assert!(csv.starts_with("along_mm,x_mm,y_mm,z_mm,in_fluid,vx_m_s"));
    assert_eq!(csv.lines().count(), 39);
}

#[test]
fn the_wake_gives_back_the_drag_that_was_put_in() {
    let (f, mut n) = (made_up(), figures());
    n.reference_area_mm2 = 64.0; // the block's front: 4 by 4 cells of 2 mm
    let w = fd::wake(&f, "+x", &n, 1.0).unwrap();
    // One body length (6 cells) behind the tail.
    near(w.behind_mm, 14.0, 1e-9);
    assert_eq!(
        (w.size, w.axes.clone()),
        ([20, 20], ["y".to_string(), "z".to_string()])
    );
    near(w.slowest, 0.5, 1e-6);
    // Half speed over 8 by 8 cells: 2 u (1 - u) = 0.5 of that area.
    near(w.cd_wake, 0.5 * 256.0 / 64.0, 1e-4);
    // The profile runs through the slow air, in m/s.
    assert_eq!(w.profile.len(), 20);
    near(w.profile[10][1] as f64, 5.0, 1e-4);
    near(w.profile[0][1] as f64, 10.0, 1e-4);
    near(w.profile[10][2] as f64, 0.25, 1e-6);
    let csv = fd::wake_csv(&w, &n);
    assert!(csv.starts_with("y_mm,z_mm,speed_along_wind_m_s,total_cp\n"));
    assert_eq!(csv.lines().count(), 401);
    // Far behind stays inside the measured space.
    let far = fd::wake(&f, "+x", &n, 50.0).unwrap();
    assert!(far.station_mm <= 56.0);
    assert!(fd::wake(&f, "sideways", &n, 1.0).is_err());
}

#[test]
fn the_skin_feels_pressure_and_rubbing() {
    let n = figures();
    let dims = [24usize, 24, 24];
    let f = Field {
        origin: [-23.0, -23.0, -23.0],
        cell: 2.0,
        dims,
        data: vec![[1.0, 0.0, 0.0, 0.3]; dims[0] * dims[1] * dims[2]],
    };
    let body = mesh("box(10, 10, 10)");
    let s = fd::surface(&body, &f, &n, "+x");
    assert_eq!(
        (s.triangles, s.cp.len(), s.cf.len()),
        (body.tris.len(), body.tris.len(), body.tris.len())
    );
    // Even pressure all round a closed body pushes it nowhere.
    near(s.cp_min as f64, 0.3, 1e-5);
    near(s.cp_max as f64, 0.3, 1e-5);
    for k in 0..3 {
        near(s.pressure_force_n[k], 0.0, 1e-9);
    }
    // The sides along the wind are rubbed downwind, the ends are not.
    let want = 2.0 * n.viscosity_m2_s * n.reynolds / n.reynolds_simulated / (n.speed_m_s * 3.0e-3);
    near(s.cf_max as f64, want, want * 1e-3);
    assert!(s.friction_force_n[0] > 0.0);
    near(
        s.friction_force_n[0],
        want * n.dynamic_pressure_pa * 400.0e-6,
        1e-9,
    );
    near(s.reversed_share, 0.0, 1e-12);
    // With the air running the other way the same skin reads as reversed.
    let back = fd::surface(&body, &f, &n, "-x");
    near(back.reversed_share, 400.0 / 600.0, 1e-6);
}

/// The byte blocks appended to a VTK XML file, by array name.
fn blocks(file: &[u8]) -> Vec<(String, usize)> {
    let mark = b"<AppendedData encoding=\"raw\">\n_";
    let at = file.windows(mark.len()).position(|w| w == mark).unwrap();
    let (head, data) = (
        std::str::from_utf8(&file[..at]).unwrap(),
        &file[at + mark.len()..],
    );
    assert!(head.starts_with("<?xml version=\"1.0\"?>\n<VTKFile type="));
    assert!(file.ends_with(b"\n</AppendedData>\n</VTKFile>\n"));
    head.split("<DataArray ")
        .skip(1)
        .map(|a| {
            let get = |k: &str| {
                let from = a.find(&format!("{k}=\"")).unwrap() + k.len() + 2;
                a[from..from + a[from..].find('"').unwrap()].to_string()
            };
            let off: usize = get("offset").parse().unwrap();
            let size = u64::from_le_bytes(data[off..off + 8].try_into().unwrap()) as usize;
            assert!(off + 8 + size <= data.len());
            (get("Name"), size)
        })
        .collect()
}

#[test]
fn the_files_open_elsewhere() {
    let (f, n) = (made_up(), figures());
    let cells = f.data.len();
    let vti = fd::vti(&f, &n);
    let head = String::from_utf8_lossy(&vti[..400]).to_string();
    assert!(
        head.contains("WholeExtent=\"0 39 0 19 0 19\" Origin=\"-20 -10 -10\" Spacing=\"2 2 2\""),
        "{head}"
    );
    assert_eq!(
        blocks(&vti),
        [
            ("velocity_m_s", cells * 12),
            ("pressure_pa", cells * 4),
            ("cp", cells * 4),
            ("solid", cells)
        ]
        .map(|(a, b)| (a.to_string(), b))
    );
    // Velocity is in m/s: the first cell moves at the wind's 10.
    let mark = b"encoding=\"raw\">\n_";
    let at = vti.windows(mark.len()).position(|w| w == mark).unwrap() + mark.len() + 8;
    near(
        f32::from_le_bytes(vti[at..at + 4].try_into().unwrap()) as f64,
        10.0,
        1e-5,
    );

    let body = mesh("box(10, 10, 10)");
    let skin = fd::surface(&body, &f, &n, "+x");
    let vtp = fd::vtp(&body, &skin, &n);
    let (v, t) = (body.verts.len(), body.tris.len());
    assert!(String::from_utf8_lossy(&vtp[..300]).contains(&format!("NumberOfPoints=\"{v}\"")));
    assert_eq!(
        blocks(&vtp),
        [
            ("Points", v * 12),
            ("connectivity", t * 12),
            ("offsets", t * 4),
            ("cp", t * 4),
            ("pressure_pa", t * 4),
            ("cf", t * 4),
            ("wall_shear_pa", t * 4)
        ]
        .map(|(a, b)| (a.to_string(), b))
    );

    let (r, _, _) = ball();
    let h = fd::history_csv(r, &n);
    assert!(h.starts_with("time_body_lengths,time_s,cd,drag_n\n"));
    assert_eq!(h.lines().count(), r.history.len() + 1);
}

#[test]
fn the_window_reads_the_last_run_through_one_door() {
    let (r, f, s) = ball();
    let none = fd::Have::default();
    assert_eq!(
        fd::call("flow_wake", &serde_json::json!({}), &none).unwrap_err(),
        "Run the wind tunnel first."
    );
    assert_eq!(
        fd::file("polar", &serde_json::json!({}), &none).unwrap_err(),
        "Run a sweep first."
    );
    let body = mesh("sphere(10)");
    let have = fd::Have {
        field: Some(f),
        report: Some(r),
        settings: Some(s),
        mesh: Some(&body),
        table: None,
    };
    let w = fd::call("flow_wake", &serde_json::json!({"behind": 0.5}), &have).unwrap();
    assert!(w["cd_wake"].as_f64().unwrap() > 0.0, "{w}");
    assert!(w["slowest"].as_f64().unwrap() < 0.9);
    let p = fd::call(
        "flow_probe",
        &serde_json::json!({"a": [-18, 0, 0], "b": [-18, 0, 14], "n": 5}),
        &have,
    )
    .unwrap();
    assert_eq!(p.as_array().unwrap().len(), 5);
    let skin = fd::call("flow_surface", &serde_json::json!({}), &have).unwrap();
    // The air stops on the nose of a ball and is drawn round its sides.
    assert!(
        skin["cp_max"].as_f64().unwrap() > 0.5 && skin["cp_min"].as_f64().unwrap() < -0.2,
        "{skin}"
    );
    // The pressure on the skin pushes it downwind, as the measured drag does.
    assert!(skin["pressure_force_n"][0].as_f64().unwrap() > 0.0);
    for kind in ["report", "history", "wake", "field", "surface"] {
        let (data, _) = fd::file(kind, &serde_json::json!({}), &have).unwrap();
        assert!(data.len() > 100, "{kind}");
    }
    let (data, ending) = fd::file("report", &serde_json::json!({}), &have).unwrap();
    let j: serde_json::Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(ending, "json");
    assert_eq!(j["numbers"]["cd"].as_f64(), Some(r.cd));
    assert!(j["surface"]["triangles"].as_u64().unwrap() > 0);
    assert!(j["wake"]["cd_wake"].is_number());
}

#[test]
fn a_sweep_asks_for_something_sensible() {
    let sw = |kind: &str, from, to, steps| Sweep {
        kind: kind.into(),
        from,
        to,
        steps,
        reference: String::new(),
    };
    assert_eq!(
        sw("angle", -4.0, 12.0, 5).values().unwrap(),
        [-4.0, 0.0, 4.0, 8.0, 12.0]
    );
    assert_eq!(sw("speed", 5.0, 5.0, 9).values().unwrap(), [5.0]);
    assert_eq!(
        sw("yaw", 0.0, 10.0, 500).values().unwrap().len(),
        fd::MOST_STEPS
    );
    assert!(sw("angle", 0.0, 120.0, 3).values().is_err());
    assert!(sw("speed", 0.0, 10.0, 3).values().is_err());
    assert!(sw("twist", 0.0, 10.0, 3).values().is_err());
    assert!(sw("angle", f64::NAN, 10.0, 3).values().is_err());
}

#[test]
fn a_polar_lifts_one_way_and_then_the_other() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let plate = mesh("box(40, 40, 4)");
    let base = Settings {
        cells: 16,
        ..settings("+x")
    };
    let sw = Sweep {
        kind: "angle".into(),
        from: -12.0,
        to: 12.0,
        steps: 2,
        reference: String::new(),
    };
    let seen = Mutex::new(Vec::new());
    let t = fd::sweep(&plate, &base, &sw, &AtomicBool::new(false), &|p, t| {
        seen.lock().unwrap().push((p, t.rows.len()));
    })
    .unwrap();
    assert_eq!(
        (t.rows.len(), t.unit.as_str(), t.reference.as_str()),
        (2, "deg", "planform")
    );
    // The reference is the plate seen from above and its chord, at every angle.
    near(t.reference_area_mm2, 1600.0, 16.0);
    near(t.reference_length_mm, 40.0, 0.4);
    let (down, up) = (&t.rows[0].n, &t.rows[1].n);
    println!(
        "cl {:.3} and {:.3}, cd {:.3} and {:.3}, cm {:.3} and {:.3}",
        down.cl, up.cl, down.cd, up.cd, down.cm, up.cm
    );
    assert!(
        down.cl < -0.1 && up.cl > 0.1,
        "cl {} and {}",
        down.cl,
        up.cl
    );
    near(down.cl, -up.cl, 0.25 * up.cl.abs());
    assert!(down.cd > 0.0 && up.cd > 0.0);
    near(up.lift_over_drag, up.cl / up.cd, 1e-12);
    assert_eq!(up.reference_area_mm2, t.reference_area_mm2);
    // Progress only goes forward and ends with every row.
    let seen = seen.into_inner().unwrap();
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0 + 1e-6));
    assert_eq!(seen.last().copied(), Some((1.0, 2)));
    let csv = fd::table_csv(&t);
    assert!(csv.starts_with("angle_of_attack_deg,cl,cd,cs,cm,lift_over_drag,"));
    assert_eq!(csv.lines().count(), 3);
    assert!(csv.lines().nth(1).unwrap().starts_with("-12,"));
    let told = fd::describe_table(&t);
    assert!(
        told.contains(&format!("12.00 | {:.3} | {:.3}", up.cl, up.cd)),
        "{told}"
    );
    // A stop before the first run gives nothing rather than half a table.
    let stopped = fd::sweep(&plate, &base, &sw, &AtomicBool::new(true), &|_, _| {});
    assert_eq!(stopped.err().as_deref(), Some("Stopped."));
}
