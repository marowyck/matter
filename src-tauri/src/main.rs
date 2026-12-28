#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;

use matter_core::extract;
use state::Session;
use std::path::PathBuf;
use tauri::Manager;

fn open_window(app: &tauri::App) -> tauri::Result<()> {
    let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?;
    // Lets the end-to-end tests connect. Never part of a release.
    #[cfg(debug_assertions)]
    let window = match std::env::var("MATTER_TEST_PORT").ok().and_then(|p| p.parse::<u16>().ok()) {
        Some(port) => window.additional_browser_args(&format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
        )),
        None => window,
    };
    window.build()?;
    Ok(())
}

fn main() {
    // The same program doubles as the isolated process that reads documents.
    if std::env::args().nth(1).as_deref() == Some(extract::WORKER_ARG) {
        return extract::worker_main();
    }
    let own_dir = std::env::var_os("MATTER_DATA_DIR").map(PathBuf::from);
    let mut builder = tauri::Builder::default();
    if own_dir.is_none() {
        // Two processes writing to the same index would fight over it.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let dir = match own_dir {
                Some(d) => d,
                None => app.path().app_local_data_dir()?,
            };
            app.manage(Session::start(app.handle().clone(), dir)?);
            open_window(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || handle.state::<Session>().keep_backups());
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("Matter could not start");
}
