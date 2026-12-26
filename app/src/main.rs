#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The desktop window around the core.
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tessel::api::{App, Secrets};

#[cfg(target_os = "macos")]
mod menu;
mod place;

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
            .add_filter(
                match ext.as_str() {
                    "tessel" => "Tessel project".into(),
                    _ => ext.to_uppercase(),
                },
                &[&ext],
            )
            .blocking_save_file();
        Ok(p.and_then(|p| p.into_path().ok()))
    })
    .await
}

const CAD: &[&str] = &[
    "step", "stp", "stl", "3mf", "obj", "ply", "off", "amf", "glb", "gltf", "svg",
];

#[tauri::command]
async fn pick_open(app: AppHandle, kind: String) -> Result<Option<PathBuf>, String> {
    away(move || {
        let (name, ends): (&str, &[&str]) = match kind.as_str() {
            "dxf" => ("Drawing", &["dxf"]),
            "cad" => ("Files of other programs", CAD),
            "board" => ("KiCad boards and diagrams", &["kicad_pcb", "kicad_sch"]),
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
                "Models",
                &[
                    "tessel", "rhai", "step", "stp", "stl", "3mf", "obj", "ply", "off", "amf",
                    "glb", "gltf", "svg",
                ],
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
    show(&path)
}
#[cfg(target_os = "macos")]
fn show(path: &std::path::Path) -> Result<(), String> {
    open(&["-R", &path.to_string_lossy()])
}
/// Explorer wants the quotes round the path only, which no other way gives.
#[cfg(windows)]
fn show(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("explorer");
    c.raw_arg(format!("/select,\"{}\"", path.display()));
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Its folder: there is no one way to point at a file.
#[cfg(not(any(target_os = "macos", windows)))]
fn show(path: &std::path::Path) -> Result<(), String> {
    open(&[&path.parent().unwrap_or(path).to_string_lossy()])
}

/// Files the computer asked to open, until the page takes them.
#[derive(Default)]
struct Handed(Mutex<Vec<PathBuf>>);
impl Handed {
    fn add(&self, l: impl IntoIterator<Item = PathBuf>) {
        (self.0.lock().unwrap_or_else(|e| e.into_inner())).extend(l);
    }
}
#[tauri::command]
fn opened(handed: State<Handed>) -> Vec<PathBuf> {
    std::mem::take(&mut *handed.0.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The page has kept everything, so the window may go.
#[tauri::command]
fn closed(window: tauri::WebviewWindow) {
    let _ = window.destroy();
}

/// Says why there is no window, as there is none to say it in.
fn alert(why: &str) {
    eprintln!("Tessel could not start: {why}");
    let text = format!("Tessel could not start. {why}");
    let mut c;
    if cfg!(target_os = "macos") {
        c = Command::new("osascript");
        // Given as an argument, so nothing in it is read as script.
        c.args([
            "-e",
            "on run a",
            "-e",
            "display alert \"Tessel\" message (item 1 of a)",
        ]);
        c.args(["-e", "end run", &text]);
    } else if cfg!(windows) {
        c = Command::new("mshta");
        let plain: String = (text.chars())
            .filter(|c| c.is_alphanumeric() || " .,:-_()\\/".contains(*c))
            .collect();
        c.arg(format!(
            "javascript:alert('{}');close()",
            plain.replace('\\', "/")
        ));
    } else {
        c = Command::new("zenity");
        c.args(["--error", "--no-markup", "--text", &text]);
    }
    let _ = c.status();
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
    let handed = Handed::default();
    // Windows and Linux name the files on the command line.
    handed.add(
        std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .filter_map(|p| std::fs::canonicalize(p).ok()),
    );
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(menu::menu)
        .on_menu_event(|app, e| menu::chosen(app, e.id().as_ref()));
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .manage(handed)
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("It can't write to its folder {}: {e}.", dir.display()))?;
            tessel::project::trouble::watch(dir.clone());
            app.manage(App::new(
                dir.clone(),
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
            if let Some(w) = app.get_webview_window("main") {
                place::put_back(&w, &dir);
                w.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            call, bin, pick_save, pick_open, open_url, reveal, tone, opened, closed
        ])
        .on_window_event(|w, e| match e {
            WindowEvent::CloseRequested { api, .. } => {
                static ASKED: AtomicBool = AtomicBool::new(false);
                if let Ok(dir) = w.app_handle().path().app_data_dir() {
                    place::keep(w, &dir);
                }
                // The page may hold a word typed just now. It has a moment to
                // hand that over; a page that hangs does not keep the app open.
                if !ASKED.swap(true, Relaxed) {
                    api.prevent_close();
                    let _ = w.emit("closing", ());
                    let _ = w.hide();
                    let w = w.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(3));
                        let _ = w.destroy();
                    });
                }
            }
            WindowEvent::Destroyed => w.state::<Arc<App>>().stop_all(),
            _ => {}
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            alert(&e.to_string());
            std::process::exit(1);
        }
    };
    app.run(|app, e| match e {
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            app.state::<Handed>()
                .add(urls.iter().filter_map(|u| u.to_file_path().ok()));
            let _ = app.emit("opened", ());
        }
        // Quit from the Dock, or the computer going off.
        RunEvent::Exit => {
            if let Some(core) = app.try_state::<Arc<App>>() {
                core.stop_all();
            }
        }
        _ => {}
    });
}
