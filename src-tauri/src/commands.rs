//! Everything the interface can ask for. Files are always named by object id,
//! never by path, and folders are only added through the system's own picker.

use matter_core::{
    filetype,
    query::{self, CategoryCount, Failure, ListQuery, Object, Page},
    roots::{self, Root},
    Engine, Status,
};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command(async)]
pub fn status(engine: State<Engine>) -> Reply<Status> {
    engine.status().map_err(text)
}

#[tauri::command(async)]
pub fn list_objects(engine: State<Engine>, query: ListQuery) -> Reply<Page> {
    engine.list(&query).map_err(text)
}

#[tauri::command(async)]
pub fn get_object(engine: State<Engine>, id: i64) -> Reply<Object> {
    engine.db().read(|c| query::get(c, id)).map_err(text)
}

#[tauri::command(async)]
pub fn categories(engine: State<Engine>) -> Reply<Vec<CategoryCount>> {
    engine.db().read(query::categories).map_err(text)
}

#[tauri::command(async)]
pub fn list_roots(engine: State<Engine>) -> Reply<Vec<Root>> {
    engine.db().read(roots::list).map_err(text)
}

/// Returns `None` when the user closes the picker without choosing.
#[tauri::command(async)]
pub fn add_root(app: AppHandle, engine: State<Engine>) -> Reply<Option<i64>> {
    let Some(path) = pick_folder(&app) else { return Ok(None) };
    engine.add_root(&path).map(Some).map_err(text)
}

fn pick_folder(app: &AppHandle) -> Option<PathBuf> {
    // Lets the automated tests answer the native picker. Not compiled into releases.
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("MATTER_TEST_PICK") {
        return Some(p.into());
    }
    app.dialog().file().set_title("Choose a folder to index").blocking_pick_folder()?.into_path().ok()
}

#[tauri::command(async)]
pub fn remove_root(engine: State<Engine>, id: i64) -> Reply<()> {
    engine.remove_root(id).map_err(text)
}

#[tauri::command(async)]
pub fn rescan(engine: State<Engine>, id: Option<i64>) -> Reply<()> {
    engine.rescan(id).map_err(text)
}

#[tauri::command(async)]
pub fn set_paused(engine: State<Engine>, paused: bool) -> Reply<()> {
    engine.set_paused(paused).map_err(text)
}

#[tauri::command(async)]
pub fn failures(engine: State<Engine>) -> Reply<Vec<Failure>> {
    engine.db().read(query::failures).map_err(text)
}

#[tauri::command(async)]
pub fn retry_failures(engine: State<Engine>) -> Reply<()> {
    engine.retry_failures().map_err(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Opened {
    Done,
    /// The file would run as a program, so the user has to confirm first.
    NeedsConfirmation,
}

#[tauri::command(async)]
pub fn open_object(app: AppHandle, engine: State<Engine>, id: i64, confirmed: bool) -> Reply<Opened> {
    let path = engine.db().read(|c| roots::authorized_path(c, id)).map_err(text)?;
    let ext = filetype::extension(&path.file_name().unwrap_or_default().to_string_lossy());
    if filetype::is_executable(&ext) && !confirmed {
        return Ok(Opened::NeedsConfirmation);
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(text)?;
    Ok(Opened::Done)
}

#[tauri::command(async)]
pub fn reveal_object(app: AppHandle, engine: State<Engine>, id: i64) -> Reply<()> {
    let path = engine.db().read(|c| roots::authorized_path(c, id)).map_err(text)?;
    app.opener().reveal_item_in_dir(path).map_err(text)
}
