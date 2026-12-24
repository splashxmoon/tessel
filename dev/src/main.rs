//! Development only: the same calls the app makes, over localhost.
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use tessel::api::{App, Secrets};
use tiny_http::{Header, Response, Server};

fn main() {
    tessel::import::worker();
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("out/dev".into()));
    let out = dir.clone();
    let kept: &'static Mutex<HashMap<String, String>> = Box::leak(Box::default());
    let app = App::new(
        dir,
        Secrets {
            get: Box::new(|k| kept.lock().unwrap().get(k).cloned()),
            set: Box::new(|k, v| {
                kept.lock().unwrap().insert(k.into(), v.into());
                Ok(())
            }),
        },
    );
    // Another port lets a second copy run beside the first.
    let at = format!(
        "127.0.0.1:{}",
        std::env::var("TESSEL_PORT").unwrap_or("5198".into())
    );
    let server = std::sync::Arc::new(Server::http(&at).expect("that port is in use"));
    let work: Vec<_> = (0..8)
        .map(|_| {
            let (server, app, out) = (server.clone(), app.clone(), out.clone());
            std::thread::spawn(move || {
                while let Ok(mut r) = server.recv() {
                    let mut body = String::new();
                    let _ = r.as_reader().read_to_string(&mut body);
                    let args: Value = serde_json::from_str(&body).unwrap_or_default();
                    let url = r.url().trim_start_matches("/api/").to_string();
                    let (kind, name) = url.split_once('/').unwrap_or(("", ""));
                    let reply = match kind {
                        "call" => app.call(name, &args).map(|v| v.to_string().into_bytes()),
                        "bin" => app.bin(name),
                        "hold" => {
                            std::thread::sleep(std::time::Duration::from_secs(6));
                            Ok(vec![])
                        }
                        "shell" => Ok(match name {
                            "pick_save" => json!(out.join(args["name"].as_str().unwrap_or("file"))),
                            "pick_open" => json!(if let (true, Ok(p)) =
                                (args["kind"] != "dxf", std::env::var("TESSEL_PICK"))
                            {
                                p
                            } else if args["kind"] == "dxf" {
                                "out/d/plate.dxf".into()
                            } else {
                                "examples/gears.rhai".into()
                            }),
                            _ => Value::Null,
                        }
                        .to_string()
                        .into_bytes()),
                        _ => Err("not found".into()),
                    };
                    let _ = match reply {
                        Ok(b) => r.respond(
                            Response::from_data(b).with_header(
                                "Content-Type: application/octet-stream"
                                    .parse::<Header>()
                                    .unwrap(),
                            ),
                        ),
                        Err(e) => r.respond(Response::from_string(e).with_status_code(400)),
                    };
                }
            })
        })
        .collect();
    println!("http://{at}");
    work.into_iter().for_each(|w| w.join().unwrap());
}
