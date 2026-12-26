//! Tessel from the command line.
use serde_json::json;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use tessel::{agent, api, cfd, export, inspect, print, raster, script, slicer};

const HELP: &str = "Tessel: CAD, 3D printing and airflow from a script

  tessel build model.rhai out.stl|out.3mf|out.png
  tessel inspect model.rhai [out.png --look JSON] [--material PLA]
  tessel check model.rhai [--printer NAME] [--material PLA]
  tessel slice model.rhai out.gcode [--printer NAME] [--material PLA] [--layer 0.2] [--infill 15] [--walls 3] [--supports] [--brim]
  tessel flow  model.rhai [--direction +x] [--speed 10] [--fluid air|water] [--cells 32] [--ground]
  tessel make  \"what to design\" out.rhai [--from model.rhai] [--with claude|codex] [--model NAME] [--effort low|medium|high|xhigh|max] [--review]
  tessel language";

fn main() {
    tessel::import::worker();
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |n: &str| args.iter().any(|a| a == n);
    let opt = |n: &str, d: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or(d.into())
    };
    let number = |n: &str, d: f64| -> Result<f64, String> {
        opt(n, &d.to_string())
            .parse()
            .map_err(|_| format!("{n} needs a number"))
    };
    let at = |i: usize| args.get(i).cloned().ok_or(HELP.to_string());
    let load = || -> Result<script::Model, String> {
        let p = at(1)?;
        tessel::files::look_in(tessel::files::beside(Path::new(&p)));
        script::build_simple(&std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?)
    };
    let save = |p: &str, d: &[u8]| std::fs::write(p, d).map_err(|e| format!("{p}: {e}"));
    let named = |n: String| {
        print::MACHINES.iter().find(|m| m.name == n).ok_or(format!(
            "Unknown printer. Known: {}",
            print::MACHINES
                .iter()
                .map(|m| m.name)
                .collect::<Vec<_>>()
                .join(", ")
        ))
    };
    let mat = print::material(&opt("--material", "PLA"));
    match args.first().map(String::as_str) {
        Some("build") => {
            let (m, out) = (load()?, at(2)?);
            let data = match Path::new(&out).extension().and_then(|e| e.to_str()) {
                Some("stl") => export::stl(&m.printed().mesh),
                Some("3mf") => export::threemf(&m.printed().parts),
                Some("step" | "stp") => {
                    let name = Path::new(&out).file_stem().and_then(|s| s.to_str());
                    let (data, whys) = tessel::step::model(&m, name.unwrap_or("Tessel model"));
                    eprintln!("{}", tessel::step::told(&m, &whys));
                    data
                }
                Some("png") => raster::sheet(&m.parts, &m.mesh, 700).png(),
                _ => return Err("The output must end in .step, .stl, .3mf or .png".into()),
            };
            save(&out, &data)?;
            m.log.iter().for_each(|l| eprintln!("{l}"));
            println!("{out}: {} triangles", m.mesh.tris.len());
        }
        Some("check") => println!(
            "{}",
            api::describe_check(&print::check(
                &load()?,
                named(opt("--printer", "Bambu Lab A1"))?,
                mat
            ))
        ),
        Some("inspect") => {
            let m = load()?;
            let ask = opt("--look", "");
            if ask.is_empty() {
                println!("{}", inspect::facts(&m).tell(mat.density));
            } else {
                let (sheet, said) = inspect::look(&m, &ask)?;
                if let Some(s) = sheet {
                    save(&at(2)?, &s.png())?;
                }
                println!("{said}");
            }
        }
        Some("slice") => {
            let s = slicer::Settings {
                layer: number("--layer", 0.2)?,
                infill: number("--infill", 15.0)?,
                walls: number("--walls", 3.0)? as usize,
                supports: flag("--supports"),
                brim: flag("--brim"),
                ..Default::default()
            };
            let printer = named(opt("--printer", "Prusa MK4"))?;
            if printer.bambu {
                return Err("Bambu printers need Bambu's own profile: build a .3mf and open it in Bambu Studio, or send it from the app.".into());
            }
            let p = slicer::slice(&load()?.solid, &s, printer, mat, &AtomicBool::new(false))?;
            save(&at(2)?, p.gcode.as_bytes())?;
            println!("{}", json!(p.summary));
        }
        Some("flow") => {
            let s = cfd::Settings {
                direction: opt("--direction", "+x"),
                speed: number("--speed", 10.0)?,
                fluid: opt("--fluid", "air"),
                cells: number("--cells", 32.0)? as u32,
                ground: flag("--ground"),
                passes: number("--passes", 2.0)?,
            };
            let (r, _) = cfd::run(&load()?.mesh, &s, &AtomicBool::new(false), &|p, _, _| {
                eprint!("\r{:3.0}%", p * 100.0)
            })?;
            eprintln!();
            println!(
                "{}\nGrid {:?}, {:.2} mm cells, {:.1} s",
                api::describe_flow(&r),
                r.grid,
                r.cell_mm,
                r.seconds
            );
        }
        Some("make") => {
            let (request, out) = (at(1)?, at(2)?);
            let tool = opt("--with", "claude");
            let from = opt("--from", "");
            let start = if from.is_empty() {
                String::new()
            } else {
                std::fs::read_to_string(&from).map_err(|e| e.to_string())?
            };
            let account = agent::Account {
                id: tool.clone(),
                tool,
                label: String::new(),
                dir: opt("--account", ""),
                ready: true,
                detail: String::new(),
                models: Vec::new(),
            };
            let effort = opt("--effort", "");
            if !effort.is_empty() && !agent::EFFORTS.contains(&effort.as_str()) {
                return Err(format!("--effort is one of {}.", agent::EFFORTS.join(", ")));
            }
            let job = agent::Job {
                account: &account,
                model: &opt("--model", ""),
                effort: &effort,
                request: &request,
                script: &start,
                level: agent::Level::Do,
                offer: None,
                drawing: None,
                circuit: None,
                history: &[],
                files: &[],
                web: flag("--web"),
                skills: &[],
                review: flag("--review"),
                cancel: &AtomicBool::new(false),
            };
            let last = std::cell::RefCell::new(None);
            let end = agent::run(&job, &api::Bench::default(), &|e| match e {
                agent::Event::Typing(_) | agent::Event::Live(..) | agent::Event::Clock(..) => {}
                agent::Event::Status(s) => eprintln!("… {s}"),
                agent::Event::Say(who, t) => eprintln!("{who:?}: {t}"),
                agent::Event::Step(_, n, s, _) => eprintln!("→ {n}: {s}"),
                agent::Event::StepDone(_, ok, s, d) => {
                    eprintln!("{} {}", if ok { "✓" } else { "✗" }, if ok { s } else { d })
                }
                agent::Event::Circuit(_) => {}
                agent::Event::Script(s) => *last.borrow_mut() = Some(s),
            });
            if let Some(s) = last.take() {
                save(&out, s.as_bytes())?;
            }
            println!("{}", end?);
        }
        Some("language") => println!("{}", script::LANGUAGE),
        _ => println!("{HELP}"),
    }
    Ok(())
}
