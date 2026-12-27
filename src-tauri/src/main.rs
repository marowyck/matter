#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;

use matter_core::{backup, extract};
use state::Session;
use std::path::PathBuf;
use tauri::Manager;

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
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let daily = |e: &matter_core::Engine| match backup::due(e.db().path()) {
                    true => backup::create(e.db()).map(drop),
                    false => Ok(()),
                };
                if let Err(e) = handle.state::<Session>().with(daily) {
                    eprintln!("matter: daily backup: {e}");
                }
            });
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("Matter could not start");
}
