#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use matter_core::{Engine, EngineEvent};
use std::path::PathBuf;
use tauri::{Emitter, Manager};

fn main() {
    tauri::Builder::default()
        // Two processes writing to the same index would fight over the same folders.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = match std::env::var_os("MATTER_DATA_DIR") {
                Some(d) => PathBuf::from(d),
                None => app.path().app_local_data_dir()?,
            };
            let handle = app.handle().clone();
            let engine = Engine::open(&dir.join("matter.db"), move |ev| {
                // The window may already be closing; there is nobody left to tell.
                let _ = match ev {
                    EngineEvent::Status(s) => handle.emit("engine:status", s),
                    EngineEvent::Changed => handle.emit("engine:changed", ()),
                };
            })?;
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::list_objects,
            commands::get_object,
            commands::categories,
            commands::list_roots,
            commands::add_root,
            commands::remove_root,
            commands::rescan,
            commands::set_paused,
            commands::failures,
            commands::retry_failures,
            commands::open_object,
            commands::reveal_object,
        ])
        .run(tauri::generate_context!())
        .expect("Matter could not start");
}
