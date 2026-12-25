#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The desktop window around the core.
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tessel::api::{App, Secrets};

type Core<'a> = State<'a, Arc<App>>;

/// Off the window's thread, so the interface never freezes.
async fn away<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn call(core: Core<'_>, name: String, args: Value) -> Result<Value, String> {
    let core = core.inner().clone();
    away(move || core.call(&name, &args)).await
}

#[tauri::command]
async fn bin(core: Core<'_>, name: String) -> Result<Response, String> {
    let core = core.inner().clone();
    away(move || core.bin(&name).map(Response::new)).await
}

#[tauri::command]
async fn pick_save(app: AppHandle, name: String) -> Result<Option<PathBuf>, String> {
    away(move || {
        let ext = name.rsplit('.').next().unwrap_or("").to_string();
        let p = app
            .dialog()
            .file()
            .set_file_name(&name)
            .add_filter(ext.to_uppercase(), &[&ext])
            .blocking_save_file();
        Ok(p.and_then(|p| p.into_path().ok()))
    })
    .await
}

const CAD: &[&str] = &["step", "stp", "stl", "3mf"];

#[tauri::command]
async fn pick_open(app: AppHandle, kind: String) -> Result<Option<PathBuf>, String> {
    away(move || {
        let (name, ends): (&str, &[&str]) = match kind.as_str() {
            "dxf" => ("Drawing", &["dxf"]),
            "cad" => ("STEP, STL or 3MF", CAD),
            "settings" => (
                "Bambu, Orca or Prusa settings",
                &[
                    "json",
                    "ini",
                    "bbscfg",
                    "bbsflmt",
                    "orca_printer",
                    "orca_filament",
                    "zip",
                    "gcode",
                ],
            ),
            _ => (
                "Tessel model or CAD file",
                &["rhai", "step", "stp", "stl", "3mf"],
            ),
        };
        let p = app
            .dialog()
            .file()
            .add_filter(name, ends)
            .blocking_pick_file();
        Ok(p.and_then(|p| p.into_path().ok()))
    })
    .await
}

fn open(args: &[&str]) -> Result<(), String> {
    let mut c = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.args(args);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("explorer");
        c.args(args.last());
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.args(args.last());
        c
    };
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only web addresses can be opened.".into());
    }
    open(&[&url])
}

#[tauri::command]
fn reveal(path: PathBuf) -> Result<(), String> {
    if !path.exists() {
        return Err("That file is gone.".into());
    }
    open(&["-R", &path.to_string_lossy()])
}

/// The window behind the page, seen for a moment at an edge being dragged.
#[tauri::command]
fn tone(window: tauri::WebviewWindow, dark: bool) {
    let (r, g, b) = if dark { (18, 19, 22) } else { (227, 230, 238) };
    let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
}

const KEYCHAIN: &str = "Tessel printer access code";

fn main() {
    tessel::import::worker();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(App::new(
                dir,
                Secrets {
                    get: Box::new(|k| {
                        keyring::Entry::new(KEYCHAIN, k)
                            .and_then(|e| e.get_password())
                            .ok()
                    }),
                    set: Box::new(|k, v| {
                        keyring::Entry::new(KEYCHAIN, k)
                            .and_then(|e| e.set_password(v))
                            .map_err(|e| {
                                format!("Could not keep the access code in the keychain: {e}")
                            })
                    }),
                },
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            call, bin, pick_save, pick_open, open_url, reveal, tone
        ])
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::Destroyed = e {
                w.state::<Arc<App>>().stop_all();
            }
        })
        .run(tauri::generate_context!())
        .expect("Tessel could not start");
}
