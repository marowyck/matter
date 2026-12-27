//! Keeps the database in step with one directory at a time.
//!
//! Everything is built on [`sync_dir`], which compares a directory listing with
//! the rows stored for it. A full scan visits every directory; a filesystem
//! event only revisits the directory it happened in.

use crate::{db::Db, filetype, fsinfo, now_ms, settings::Settings, Error, Result};
use rusqlite::{params, OptionalExtension, Transaction};
use std::{
    collections::{HashMap, HashSet},
    io::ErrorKind,
    path::{Path, MAIN_SEPARATOR},
};

const PROJECT_FILES: &[&str] = &["package.json", "cargo.toml", "pyproject.toml", "go.mod", "composer.json", "pom.xml"];
/// Build output, skipped only next to a project manifest because the names are ordinary words.
const BUILD_DIRS: &[&str] = &["target", "dist", "build", "out"];

/// Exclusion rules compiled for fast lookup.
pub struct Exclusions {
    names: HashSet<String>,
    paths: Vec<String>,
    exts: HashSet<String>,
}

impl Exclusions {
    pub fn new(s: &Settings) -> Self {
        let (paths, names): (Vec<_>, Vec<_>) =
            s.excluded_dirs.iter().map(|d| d.to_lowercase()).partition(|d| Path::new(d).is_absolute());
        Self { names: names.into_iter().collect(), paths, exts: s.excluded_exts.iter().cloned().collect() }
    }

    pub fn dir(&self, path: &str, name: &str) -> bool {
        self.names.contains(&name.to_lowercase()) || self.paths.iter().any(|p| fsinfo::is_within(path, p))
    }

    /// Whether `path`, or any folder between it and `root`, is excluded.
    pub fn below(&self, root: &str, path: &str) -> bool {
        let root = Path::new(root);
        Path::new(path)
            .ancestors()
            .take_while(|a| *a != root && a.starts_with(root))
            .any(|a| self.dir(&a.to_string_lossy(), &a.file_name().unwrap_or_default().to_string_lossy()))
    }
}

struct Entry {
    path: String,
    name: String,
    is_dir: bool,
    size: i64,
    created: Option<i64>,
    modified: Option<i64>,
    cloud: bool,
}

struct Row {
    id: i64,
    path: String,
    is_dir: bool,
    size: i64,
    modified: Option<i64>,
    deleted: bool,
}

#[derive(Default, Debug)]
pub struct DirSync {
    /// Every sub-directory that should be visited by a full scan.
    pub subdirs: Vec<String>,
    /// Those that were not known before.
    pub new_dirs: Vec<String>,
    pub files: usize,
    pub changed: usize,
}

/// Range of paths strictly inside `dir`, usable with the index on `path`.
fn subtree(dir: &str) -> (String, String) {
    let base = dir.trim_end_matches(MAIN_SEPARATOR);
    let after = char::from(MAIN_SEPARATOR as u8 + 1);
    (format!("{base}{MAIN_SEPARATOR}"), format!("{base}{after}"))
}

/// Reconciles the direct children of `dir`. The caller serializes calls.
pub fn sync_dir(db: &Db, ex: &Exclusions, root_id: i64, root: &str, dir: &str) -> Result<DirSync> {
    let mut out = DirSync::default();
    let listing = match std::fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            // An unplugged drive must not look like thousands of deletions.
            if Path::new(root).is_dir() && dir != root {
                out.changed = db.write(|tx| mark_deleted(tx, dir))?;
            }
            return Ok(out);
        }
        Err(e) => {
            db.write(|tx| record_error(tx, Some(root_id), None, dir, "scan", &e.to_string()))?;
            return Ok(out);
        }
    };

    let (mut entries, mut names, mut unreadable) = (Vec::new(), HashSet::new(), false);
    for item in listing {
        let Ok(item) = item else {
            unreadable = true;
            continue;
        };
        let Ok(name) = item.file_name().into_string() else { continue };
        names.insert(name.to_lowercase());
        // Symbolic links and junctions are not followed, which also rules out cycles.
        // On Windows this metadata comes with the listing, so no file is opened.
        let Ok(meta) = item.metadata() else {
            unreadable = true;
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Ok(path) = item.path().into_os_string().into_string() else { continue };
        entries.push(Entry {
            path,
            name,
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() as i64 },
            created: fsinfo::created_ms(&meta),
            modified: fsinfo::modified_ms(&meta),
            cloud: fsinfo::is_cloud_only(&meta),
        });
    }
    let is_project = PROJECT_FILES.iter().any(|f| names.contains(*f));
    let kind = if names.contains(".git") {
        "repository"
    } else if is_project {
        "project"
    } else {
        "directory"
    };
    entries.retain(|e| {
        if e.is_dir {
            !ex.dir(&e.path, &e.name) && !(is_project && BUILD_DIRS.contains(&e.name.to_lowercase().as_str()))
        } else {
            !ex.exts.contains(&filetype::extension(&e.name))
        }
    });

    let known: HashMap<String, Row> = db.read(|c| {
        let mut st = c.prepare_cached(
            "SELECT id, path, kind <> 'file', size, modified_at, deleted_at IS NOT NULL FROM objects WHERE parent = ?1",
        )?;
        let rows = st.query_map([dir], |r| {
            Ok(Row {
                id: r.get(0)?,
                path: r.get(1)?,
                is_dir: r.get(2)?,
                size: r.get(3)?,
                modified: r.get(4)?,
                deleted: r.get(5)?,
            })
        })?;
        let mut map = HashMap::new();
        for r in rows {
            let r = r?;
            map.insert(r.path.to_lowercase(), r);
        }
        Ok(map)
    })?;

    let mut present = HashSet::new();
    let mut changes = Vec::new();
    for e in &entries {
        let key = e.path.to_lowercase();
        let row = known.get(&key);
        present.insert(key);
        if e.is_dir {
            out.subdirs.push(e.path.clone());
            if row.is_none_or(|r| r.deleted) {
                out.new_dirs.push(e.path.clone());
            }
        } else {
            out.files += 1;
        }
        let same = row.is_some_and(|r| {
            !r.deleted
                && r.is_dir == e.is_dir
                && r.path == e.path
                && (e.is_dir || (r.size == e.size && r.modified == e.modified))
        });
        if !same {
            changes.push((e, fsinfo::file_key(Path::new(&e.path)), row));
        }
    }
    // If part of the listing failed, absence proves nothing.
    let gone: Vec<&Row> =
        known.iter().filter(|(k, r)| !unreadable && !r.deleted && !present.contains(*k)).map(|(_, r)| r).collect();

    let (kind_now, had_error): (Option<String>, bool) = db.read(|c| {
        Ok((
            c.query_row("SELECT kind FROM objects WHERE path = ?1", [dir], |r| r.get(0)).optional()?,
            c.query_row(
                "SELECT EXISTS(SELECT 1 FROM indexing_errors WHERE path = ?1 AND stage = 'scan')",
                [dir],
                |r| r.get(0),
            )?,
        ))
    })?;
    let kind_changed = kind_now.is_some_and(|k| k != kind);
    if changes.is_empty() && gone.is_empty() && !kind_changed && !had_error {
        return Ok(out);
    }

    out.changed = changes.len() + gone.len();
    db.write(|tx| {
        for (e, key, row) in &changes {
            upsert(tx, root_id, dir, e, key.as_deref(), *row)?;
        }
        for r in &gone {
            mark_deleted(tx, &r.path)?;
        }
        if kind_changed {
            tx.execute("UPDATE objects SET kind = ?2, category = ?2 WHERE path = ?1", [dir, kind])?;
            // Everything below now belongs to something else.
            let (lo, hi) = subtree(dir);
            tx.execute(
                "UPDATE objects SET relate_pending = 1 WHERE path = ?1 OR (path > ?2 AND path < ?3)",
                [dir, &lo, &hi],
            )?;
        }
        tx.execute("DELETE FROM indexing_errors WHERE path = ?1 AND stage = 'scan'", [dir])?;
        Ok(())
    })?;
    Ok(out)
}

/// Registers the root folder itself, so its children have a parent object.
pub fn ensure_root_object(db: &Db, root_id: i64, root: &str) -> Result<()> {
    let meta = std::fs::metadata(root).map_err(|e| Error::io(root, e))?;
    let p = Path::new(root);
    let entry = Entry {
        path: root.into(),
        name: p.file_name().map_or_else(|| root.to_string(), |n| n.to_string_lossy().into_owned()),
        is_dir: true,
        size: 0,
        created: fsinfo::created_ms(&meta),
        modified: fsinfo::modified_ms(&meta),
        cloud: false,
    };
    let parent = p.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    db.write(|tx| {
        let live: bool =
            tx.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE path = ?1 AND deleted_at IS NULL)", [root], |r| {
                r.get(0)
            })?;
        if !live {
            // No file key: a root is identified by the path the user chose.
            let row = tx
                .query_row("SELECT id FROM objects WHERE path = ?1", [root], |r| r.get(0))
                .optional()?
                .map(|id| Row { id, path: root.into(), is_dir: true, size: 0, modified: None, deleted: true });
            upsert(tx, root_id, &parent, &entry, None, row.as_ref())?;
        }
        Ok(())
    })
}

fn upsert(tx: &Transaction, root_id: i64, parent: &str, e: &Entry, key: Option<&str>, row: Option<&Row>) -> Result<()> {
    let now = now_ms();
    let ext = if e.is_dir { String::new() } else { filetype::extension(&e.name) };
    let ft = filetype::detect(&e.name, &ext);
    let category = if e.is_dir { "directory" } else { ft.category };
    let kind = if e.is_dir { "directory" } else { "file" };
    let status = match (e.is_dir, e.cloud) {
        (true, _) => "none",
        (_, true) => "cloud_only",
        _ => "pending",
    };

    // The same path wins over the same file key: editors often save by replacing the file.
    if let Some(r) = row {
        let content = !e.is_dir && (r.size != e.size || r.modified != e.modified || r.is_dir != e.is_dir);
        tx.prepare_cached(
            "UPDATE objects SET root_id = ?2, path = ?3, name = ?4, size = ?5, created_at = ?6, modified_at = ?7,
                    indexed_at = ?8, file_key = ?9, deleted_at = NULL, relate_pending = 1,
                    kind = CASE WHEN (kind = 'file') = (?10 = 'file') THEN kind ELSE ?10 END,
                    category = CASE WHEN (kind = 'file') = (?10 = 'file') THEN category ELSE ?11 END,
                    hash = CASE WHEN ?12 THEN NULL ELSE hash END,
                    extraction_status = CASE WHEN ?12 THEN ?13 ELSE extraction_status END
             WHERE id = ?1",
        )?
        .execute(params![
            r.id, root_id, e.path, e.name, e.size, e.created, e.modified, now, key, kind, category, content, status
        ])?;
        if r.deleted {
            log_event(tx, r.id, "restored", None)?;
        } else if content {
            log_event(tx, r.id, "modified", None)?;
        }
        let unhashed: bool =
            tx.query_row("SELECT kind = 'file' AND hash IS NULL FROM objects WHERE id = ?1", [r.id], |r| r.get(0))?;
        if unhashed && !e.cloud {
            queue_content(tx, r.id)?;
        }
        return Ok(());
    }

    if let Some(key) = key {
        // Creation time guards against a file index reused after a deletion.
        let moved: Option<(i64, String, i64, Option<i64>)> = tx
            .prepare_cached(
                "SELECT id, path, size, modified_at FROM objects
                 WHERE file_key = ?1 AND created_at IS ?2 AND (kind = 'file') = ?3 ORDER BY deleted_at IS NOT NULL",
            )?
            .query_row(params![key, e.created, !e.is_dir], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        // A hard link shares the key, but its other path still exists.
        let moved = moved.filter(|(_, old, ..)| {
            old.to_lowercase() == e.path.to_lowercase() || std::fs::symlink_metadata(old).is_err()
        });
        if let Some((id, old, size, modified)) = moved {
            tx.prepare_cached(
                "UPDATE objects SET root_id = ?2, path = ?3, parent = ?4, name = ?5, ext = ?6, mime = ?7,
                        category = CASE WHEN kind = 'file' THEN ?8 ELSE category END,
                        size = ?9, modified_at = ?10, indexed_at = ?11, deleted_at = NULL, relate_pending = 1 WHERE id = ?1",
            )?
            .execute(params![id, root_id, e.path, parent, e.name, ext, ft.mime, category, e.size, e.modified, now])?;
            if e.is_dir {
                move_subtree(tx, root_id, &old, &e.path)?;
            }
            log_event(tx, id, "moved", Some(&old))?;
            if !e.is_dir && !e.cloud && (size != e.size || modified != e.modified) {
                tx.execute("UPDATE objects SET hash = NULL, extraction_status = 'pending' WHERE id = ?1", [id])?;
                queue_content(tx, id)?;
            }
            return Ok(());
        }
    }

    tx.prepare_cached(
        "INSERT INTO objects(root_id, kind, path, parent, name, ext, mime, category, size, created_at, modified_at,
                             indexed_at, file_key, extraction_status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(params![
        root_id,
        kind,
        e.path,
        parent,
        e.name,
        ext,
        if e.is_dir { None } else { ft.mime },
        category,
        e.size,
        e.created,
        e.modified,
        now,
        key,
        status
    ])?;
    let id = tx.last_insert_rowid();
    log_event(tx, id, "indexed", None)?;
    if !e.is_dir && !e.cloud {
        queue_content(tx, id)?;
    }
    Ok(())
}

/// Rewrites the paths of everything below a renamed directory, keeping identities.
fn move_subtree(tx: &Transaction, root_id: i64, old: &str, new: &str) -> Result<()> {
    let (lo, hi) = subtree(new);
    // Rows already registered under the new path are duplicates of the ones being moved.
    tx.execute("DELETE FROM objects WHERE path > ?1 AND path < ?2", [&lo, &hi])?;
    let (lo, hi) = subtree(old);
    tx.execute(
        "UPDATE objects SET root_id = ?1, path = ?2 || substr(path, length(?3) + 1),
                parent = ?2 || substr(parent, length(?3) + 1), relate_pending = 1
         WHERE path > ?4 AND path < ?5",
        params![root_id, new, old, lo, hi],
    )?;
    Ok(())
}

/// Hides an object and everything below it. Returns how many were affected.
fn mark_deleted(tx: &Transaction, path: &str) -> Result<usize> {
    let (lo, hi) = subtree(path);
    let hit = "(path = ?1 OR (path > ?2 AND path < ?3))";
    tx.execute(
        &format!("INSERT INTO object_events(object_id, kind, at) SELECT id, 'deleted', ?4 FROM objects WHERE {hit} AND deleted_at IS NULL"),
        params![path, lo, hi, now_ms()],
    )?;
    tx.execute(
        &format!("DELETE FROM indexing_jobs WHERE object_id IN (SELECT id FROM objects WHERE {hit})"),
        [path, &lo, &hi],
    )?;
    tx.execute(&format!("DELETE FROM indexing_errors WHERE {hit}"), [path, &lo, &hi])?;
    Ok(tx.execute(
        &format!("UPDATE objects SET deleted_at = ?4 WHERE {hit} AND deleted_at IS NULL"),
        params![path, lo, hi, now_ms()],
    )?)
}

pub fn queue_content(tx: &Transaction, object_id: i64) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO indexing_jobs(kind, object_id, queued_at) VALUES ('content', ?1, ?2)
         ON CONFLICT(object_id) WHERE kind = 'content'
         DO UPDATE SET status = 'queued', attempts = 0, not_before = 0",
    )?
    .execute(params![object_id, now_ms()])?;
    Ok(())
}

pub fn log_event(tx: &Transaction, object_id: i64, kind: &str, detail: Option<&str>) -> Result<()> {
    tx.prepare_cached("INSERT INTO object_events(object_id, kind, detail, at) VALUES (?1, ?2, ?3, ?4)")?
        .execute(params![object_id, kind, detail, now_ms()])?;
    Ok(())
}

pub fn record_error(
    tx: &Transaction,
    root: Option<i64>,
    object: Option<i64>,
    path: &str,
    stage: &str,
    message: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO indexing_errors(root_id, object_id, path, stage, message, occurred_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(path, stage) DO UPDATE SET message = excluded.message, occurred_at = excluded.occurred_at",
        params![root, object, path, stage, message, now_ms()],
    )?;
    Ok(())
}
