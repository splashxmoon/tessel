//! The menus at the top of the screen on a Mac. A choice goes to the page,
//! which does what its own buttons do.
use tauri::menu::{
    AboutMetadata, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu, WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// Choices for the page: its name for it, what it says, its keys. An empty
/// name is a line between.
type Row = (&'static str, &'static str, &'static str);
const FILE: &[Row] = &[
    ("new", "New", "Cmd+N"),
    ("open", "Open...", "Cmd+O"),
    ("unsaved", "Unsaved Work", ""),
    ("", "", ""),
    ("save", "Save", "Cmd+S"),
    ("saveas", "Save As...", "Cmd+Shift+S"),
    ("share", "Save a Copy to Share...", ""),
    ("revert", "Go Back to the Saved File", ""),
    ("", "", ""),
    ("insert", "Insert a Model...", ""),
];
const EXPORT: &[Row] = &[
    ("step", "STEP...", ""),
    ("3mf", "3MF...", ""),
    ("stl", "STL...", ""),
    ("png", "Picture...", ""),
    ("rhai", "Script...", ""),
];
const VIEW: &[Row] = &[
    ("draft", "Draft", "Cmd+1"),
    ("design", "Design", "Cmd+2"),
    ("electronics", "Electronics", "Cmd+3"),
    ("print", "Print", "Cmd+4"),
    ("sim", "Simulate", "Cmd+5"),
    ("", "", ""),
    ("versions", "Versions", ""),
    ("agent", "Show or Hide the Agent", "Cmd+B"),
    ("side", "Show or Hide the Side Panel", "Alt+Cmd+B"),
    ("only", "Only the Model", "Cmd+."),
    ("", "", ""),
    ("search", "Search Everything", "Cmd+K"),
];
const HELP: &[Row] = &[
    ("keys", "Keyboard Shortcuts", ""),
    ("report", "Problem Report...", ""),
];

fn add(app: &AppHandle, to: &Submenu<Wry>, rows: &[Row]) -> tauri::Result<()> {
    for &(id, text, keys) in rows {
        if id.is_empty() {
            to.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            let keys = (!keys.is_empty()).then_some(keys);
            to.append(&MenuItem::with_id(app, id, text, true, keys)?)?;
        }
    }
    Ok(())
}

pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let line = || PredefinedMenuItem::separator(app);
    let about = AboutMetadata {
        name: Some("Tessel".into()),
        version: Some(app.package_info().version.to_string()),
        comments: Some("Open source CAD where AI agents help you design and test".into()),
        license: Some("MIT".into()),
        ..Default::default()
    };
    let own = Submenu::with_items(
        app,
        "Tessel",
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &line()?,
            &PredefinedMenuItem::services(app, None)?,
            &line()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &line()?,
            // Its own, so that quitting goes the way closing does.
            &MenuItem::with_id(app, "quit", "Quit Tessel", true, Some("Cmd+Q"))?,
        ],
    )?;
    let file = Submenu::new(app, "File", true)?;
    add(app, &file, FILE)?;
    let export = Submenu::new(app, "Export", true)?;
    add(app, &export, EXPORT)?;
    let rest: [&dyn IsMenuItem<Wry>; 3] = [
        &export,
        &line()?,
        &PredefinedMenuItem::close_window(app, None)?,
    ];
    file.append_items(&rest)?;
    let edit = Submenu::new(app, "Edit", true)?;
    add(
        app,
        &edit,
        &[
            ("undo", "Undo", "Cmd+Z"),
            ("redo", "Redo", "Cmd+Shift+Z"),
            ("", "", ""),
        ],
    )?;
    // The system's own, which work in every text field.
    edit.append_items(&[
        &PredefinedMenuItem::cut(app, None)?,
        &PredefinedMenuItem::copy(app, None)?,
        &PredefinedMenuItem::paste(app, None)?,
        &PredefinedMenuItem::select_all(app, None)?,
    ])?;
    let view = Submenu::new(app, "View", true)?;
    add(app, &view, VIEW)?;
    view.append_items(&[&line()?, &PredefinedMenuItem::fullscreen(app, None)?])?;
    let window = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    let help = Submenu::new(app, "Help", true)?;
    add(app, &help, HELP)?;
    Menu::with_items(app, &[&own, &file, &edit, &view, &window, &help])
}

pub fn chosen(app: &AppHandle, id: &str) {
    if id == "quit" {
        match app.get_webview_window("main") {
            Some(w) => drop(w.close()),
            None => app.exit(0),
        }
    } else {
        let _ = app.emit("menu", id);
    }
}
