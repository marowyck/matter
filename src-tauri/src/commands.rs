//! Everything the interface can ask for. Files are always named by object id,
//! never by path, and folders are only added through the system's own picker.

use crate::state::Session;
use matter_core::{
    backup::{self, Backup},
    collections::{self, Collection, CollectionInput, Suggestion},
    filetype,
    graph::{self, Graph, GraphQuery},
    query::{self, Count, Detail, Failure, ListQuery, Overview, Page},
    relate::{self, Decision},
    roots::{self, Root},
    settings::Settings,
    spaces::{self, Related, Space, SpaceInput},
    tags::{self, Tag},
    timeline::{self, Bucket, Entry, TimelineQuery},
    Error, Status,
};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{ipc::Response, AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

type S<'a> = State<'a, Session>;
type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Defines commands that only read, or only write, the open database.
macro_rules! database {
    ($mode:ident: $($name:ident($($arg:ident: $ty:ty),*) -> $out:ty = $body:expr;)*) => {$(
        #[tauri::command(async)]
        pub fn $name(s: S, $($arg: $ty),*) -> Reply<$out> {
            s.with(|e| e.db().$mode(|c| {
                let run: &dyn Fn(&matter_core::db::Connection) -> matter_core::Result<$out> = &$body;
                run(c)
            })).map_err(text)
        }
    )*};
}

database! { read:
    list_objects(query: ListQuery) -> Page = |c| query::list(c, &query);
    object_detail(id: i64) -> Detail = |c| query::detail(c, id);
    overview() -> Overview = |c| query::overview(c);
    list_roots() -> Vec<Root> = |c| roots::list(c);
    failures() -> Vec<Failure> = |c| query::failures(c);
    extraction_stats() -> Vec<Count> = |c| query::extraction(c);
    graph_overview(query: GraphQuery) -> Graph = |c| graph::overview(c, &query);
    graph_neighbours(id: i64, limit: u32) -> Graph = |c| graph::neighbours(c, id, limit);
    graph_among(ids: Vec<i64>) -> Graph = |c| graph::induced(c, &ids[..ids.len().min(800)]);
    list_spaces() -> Vec<Space> = |c| spaces::list(c);
    related_spaces(id: i64) -> Vec<Related> = |c| spaces::related(c, id);
    list_collections(space: Option<i64>) -> Vec<Collection> = |c| collections::list(c, space);
    collection_suggestions() -> Vec<Suggestion> = |c| collections::suggestions(c);
    list_tags() -> Vec<Tag> = |c| tags::list(c);
    timeline_buckets(query: TimelineQuery) -> Vec<Bucket> = |c| timeline::buckets(c, &query);
    timeline_entries(query: TimelineQuery) -> Vec<Entry> = |c| timeline::entries(c, &query);
}

database! { write:
    decide_connection(id: i64, decision: Decision) -> () = |c| relate::decide(c, id, decision);
    connect_objects(source: i64, target: i64, kind: String) -> i64 = |c| relate::connect(c, source, target, &kind);
    change_connection(id: i64, kind: String) -> i64 = |c| relate::change_type(c, id, &kind);
    save_space(id: Option<i64>, space: SpaceInput) -> i64 = |c| spaces::save(c, id, &space);
    delete_space(id: i64) -> () = |c| spaces::delete(c, id);
    touch_space(id: i64) -> () = |c| spaces::touch(c, id);
    add_to_space(id: i64, objects: Vec<i64>) -> () = |c| spaces::add(c, id, &objects);
    remove_from_space(id: i64, objects: Vec<i64>) -> () = |c| spaces::remove(c, id, &objects);
    save_collection(id: Option<i64>, collection: CollectionInput) -> i64 = |c| collections::save(c, id, &collection);
    delete_collection(id: i64) -> () = |c| collections::delete(c, id);
    add_to_collection(id: i64, objects: Vec<i64>) -> () = |c| collections::add(c, id, &objects);
    remove_from_collection(id: i64, objects: Vec<i64>) -> () = |c| collections::remove(c, id, &objects);
    add_tag(object: i64, name: String) -> () = |c| tags::add(c, object, &name);
    remove_tag(object: i64, tag: i64) -> () = |c| tags::remove(c, object, tag);
    rename_tag(id: i64, name: String) -> () = |c| tags::rename(c, id, &name);
    delete_tag(id: i64) -> () = |c| tags::delete(c, id);
}

#[tauri::command(async)]
pub fn status(s: S) -> Reply<Status> {
    s.with(|e| e.status()).map_err(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    sample: bool,
    notice: Option<String>,
    version: &'static str,
}

#[tauri::command(async)]
pub fn environment(s: S) -> Environment {
    Environment { sample: s.is_sample(), notice: s.take_notice(), version: env!("CARGO_PKG_VERSION") }
}

#[tauri::command(async)]
pub fn use_sample(s: S, on: bool) -> Reply<()> {
    s.use_sample(on).map_err(text)
}

/// Returns `None` when the user closes the picker without choosing.
#[tauri::command(async)]
pub fn add_root(app: AppHandle, s: S) -> Reply<Option<i64>> {
    if s.is_sample() {
        return Err("Leave the sample environment before adding your own folders".into());
    }
    let Some(path) = pick_folder(&app) else { return Ok(None) };
    s.with(|e| e.add_root(&path)).map(Some).map_err(text)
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
pub fn remove_root(s: S, id: i64) -> Reply<()> {
    s.with(|e| e.remove_root(id)).map_err(text)
}

#[tauri::command(async)]
pub fn rescan(s: S, id: Option<i64>) -> Reply<()> {
    s.with(|e| e.rescan(id)).map_err(text)
}

#[tauri::command(async)]
pub fn set_paused(s: S, paused: bool) -> Reply<()> {
    s.with(|e| e.set_paused(paused)).map_err(text)
}

#[tauri::command(async)]
pub fn retry_failures(s: S) -> Reply<()> {
    s.with(|e| e.retry_failures()).map_err(text)
}

#[tauri::command(async)]
pub fn get_settings(s: S) -> Reply<Settings> {
    s.with(|e| Ok(e.settings())).map_err(text)
}

#[tauri::command(async)]
pub fn update_settings(s: S, settings: Settings) -> Reply<()> {
    s.with(|e| e.update_settings(settings)).map_err(text)
}

#[tauri::command(async)]
pub fn list_backups(s: S) -> Reply<Vec<Backup>> {
    s.with(|e| Ok(backup::list(e.db().path()))).map_err(text)
}

#[tauri::command(async)]
pub fn create_backup(s: S) -> Reply<Backup> {
    // The path is taken first, so other commands do not wait for the copy.
    let path = s.with(|e| Ok(e.db().path().to_path_buf())).map_err(text)?;
    backup::create(&path).map_err(text)
}

#[tauri::command(async)]
pub fn restore_backup(s: S, name: String) -> Reply<()> {
    s.restore(&name).map_err(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Opened {
    Done,
    /// The file would run as a program, so the user has to confirm first.
    NeedsConfirmation,
}

fn path_of(s: &S, id: i64) -> Reply<PathBuf> {
    s.with(|e| e.db().read(|c| roots::authorized_path(c, id))).map_err(text)
}

#[tauri::command(async)]
pub fn open_object(app: AppHandle, s: S, id: i64, confirmed: bool) -> Reply<Opened> {
    let path = path_of(&s, id)?;
    let ext = filetype::extension(&path.file_name().unwrap_or_default().to_string_lossy());
    if filetype::is_executable(&ext) && !confirmed {
        return Ok(Opened::NeedsConfirmation);
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(text)?;
    Ok(Opened::Done)
}

#[tauri::command(async)]
pub fn reveal_object(app: AppHandle, s: S, id: i64) -> Reply<()> {
    app.opener().reveal_item_in_dir(path_of(&s, id)?).map_err(text)
}

const MAX_PREVIEW: u64 = 12 << 20;

/// Bytes of an image, for the inspector. Shown only as an image, so SVG scripts never run.
#[tauri::command(async)]
pub fn image_preview(s: S, id: i64) -> Reply<Response> {
    let o = s.with(|e| e.db().read(|c| query::get(c, id))).map_err(text)?;
    if !matches!(o.ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif") {
        return Err("No preview for this format".into());
    }
    if o.extraction_status == "cloud_only" {
        return Err("This image is only in the cloud".into());
    }
    let path = path_of(&s, id)?;
    let size = std::fs::metadata(&path).map_err(|e| text(Error::io(&path, e)))?.len();
    if size > MAX_PREVIEW {
        return Err("This image is too large to preview".into());
    }
    std::fs::read(&path).map(Response::new).map_err(|e| text(Error::io(&path, e)))
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        list_objects,
        object_detail,
        overview,
        list_roots,
        failures,
        extraction_stats,
        graph_overview,
        graph_neighbours,
        graph_among,
        list_spaces,
        related_spaces,
        list_collections,
        collection_suggestions,
        list_tags,
        timeline_buckets,
        timeline_entries,
        decide_connection,
        connect_objects,
        change_connection,
        save_space,
        delete_space,
        touch_space,
        add_to_space,
        remove_from_space,
        save_collection,
        delete_collection,
        add_to_collection,
        remove_from_collection,
        add_tag,
        remove_tag,
        rename_tag,
        delete_tag,
        status,
        environment,
        use_sample,
        add_root,
        remove_root,
        rescan,
        set_paused,
        retry_failures,
        get_settings,
        update_settings,
        list_backups,
        create_backup,
        restore_backup,
        open_object,
        reveal_object,
        image_preview,
    ]
}
