//! The folders the user allowed Matter to read.

use crate::{db::Db, fsinfo, now_ms, Error, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
    pub last_scan_at: Option<i64>,
    pub available: bool,
    pub files: i64,
    pub bytes: i64,
}

pub fn list(c: &Connection) -> Result<Vec<Root>> {
    let mut st = c.prepare_cached(
        "SELECT r.id, r.path, r.added_at, r.last_scan_at, r.available, count(o.id), coalesce(sum(o.size), 0)
         FROM indexing_roots r
         LEFT JOIN objects o ON o.root_id = r.id AND o.kind = 'file' AND o.deleted_at IS NULL
         GROUP BY r.id ORDER BY r.path",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Root {
            id: r.get(0)?,
            path: r.get(1)?,
            added_at: r.get(2)?,
            last_scan_at: r.get(3)?,
            available: r.get(4)?,
            files: r.get(5)?,
            bytes: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Id and path only, for the engine's own lookups.
pub fn paths(c: &Connection) -> Result<Vec<(i64, String)>> {
    let mut st = c.prepare_cached("SELECT id, path FROM indexing_roots")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Validates a folder chosen by the user and registers it.
pub fn add(db: &Db, path: &Path) -> Result<(i64, String)> {
    let full = fsinfo::canonical(path).map_err(|e| Error::io(path, e))?;
    if !full.is_dir() {
        return Err(Error::Invalid(format!("{} is not a folder", full.display())));
    }
    let full = full
        .into_os_string()
        .into_string()
        .map_err(|_| Error::Invalid("The folder name is not valid Unicode".into()))?;
    db.write(|tx| {
        for (_, other) in paths(tx)? {
            if fsinfo::is_within(&full, &other) {
                return Err(Error::Invalid(format!("Already covered by {other}")));
            }
            if fsinfo::is_within(&other, &full) {
                return Err(Error::Invalid(format!("Contains {other}, which is already indexed. Remove it first.")));
            }
        }
        tx.execute("INSERT INTO indexing_roots(path, added_at) VALUES (?1, ?2)", params![full, now_ms()])?;
        Ok((tx.last_insert_rowid(), full))
    })
}

/// Resolves an object to a path that is still inside its authorized folder.
///
/// The path is resolved again at the time of use, so a folder swapped for a
/// link cannot lead outside the authorized root.
pub fn authorized_path(c: &Connection, object_id: i64) -> Result<std::path::PathBuf> {
    let (path, root): (String, String) = c
        .query_row(
            "SELECT o.path, r.path FROM objects o JOIN indexing_roots r ON r.id = o.root_id
             WHERE o.id = ?1 AND o.deleted_at IS NULL",
            [object_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Error::NotFound(object_id),
            e => e.into(),
        })?;
    let real = fsinfo::canonical(Path::new(&path)).map_err(|e| Error::io(&path, e))?;
    if !fsinfo::is_within(&real.to_string_lossy(), &root) {
        return Err(Error::Invalid(format!("{path} now points outside the indexed folder")));
    }
    Ok(real)
}
