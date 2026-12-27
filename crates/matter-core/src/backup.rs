//! Backups of Matter's own database, and recovery when it is damaged.

use crate::{now_ms, Error, Result};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};

const KEEP: usize = 7;
const DAY_MS: i64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, Serialize)]
pub struct Backup {
    /// File name, which is also how a backup is chosen.
    pub name: String,
    pub at: i64,
    pub bytes: u64,
}

fn dir(db_path: &Path) -> PathBuf {
    let stem = db_path.file_stem().unwrap_or_default().to_string_lossy();
    db_path.with_file_name(format!("{stem}-backups"))
}

pub fn list(db_path: &Path) -> Vec<Backup> {
    let mut v: Vec<Backup> = std::fs::read_dir(dir(db_path))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let at = name.strip_prefix("matter-")?.strip_suffix(".db")?.parse().ok()?;
            Some(Backup { name, at, bytes: e.metadata().ok()?.len() })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.at));
    v
}

/// Writes a compact, consistent copy while the database stays in use. It has its
/// own connection, so nothing else waits for it.
pub fn create(db_path: &Path) -> Result<Backup> {
    let d = dir(db_path);
    std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    let at = now_ms();
    let name = format!("matter-{at}.db");
    let (tmp, file) = (d.join(format!("{name}.tmp")), d.join(&name));
    Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?
        .execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
    std::fs::rename(&tmp, &file).map_err(|e| Error::io(&file, e))?;
    for old in list(db_path).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(d.join(old.name));
    }
    let bytes = std::fs::metadata(&file).map_err(|e| Error::io(&file, e))?.len();
    Ok(Backup { name, at, bytes })
}

pub fn due(db_path: &Path) -> bool {
    list(db_path).first().is_none_or(|b| now_ms() - b.at > DAY_MS)
}

/// Checks the whole database and then backs it up when a day has passed. This can
/// take many seconds on a large index, so it never runs while someone waits.
/// Returns false when the database is damaged; the next start then restores it.
pub fn daily(db_path: &Path) -> Result<bool> {
    if !due(db_path) {
        return Ok(true);
    }
    if !healthy(db_path) {
        let mark = damage_mark(db_path);
        std::fs::write(&mark, "").map_err(|e| Error::io(&mark, e))?;
        return Ok(false);
    }
    create(db_path).map(|_| true)
}

fn damage_mark(db_path: &Path) -> PathBuf {
    db_path.with_extension("damaged")
}

/// Whether the file opens as a Matter database, without reading all of it.
fn opens(path: &Path) -> bool {
    let check = || -> rusqlite::Result<bool> {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        c.query_row("SELECT count(*) FROM objects", [], |_| Ok(()))?;
        Ok(v > 0)
    };
    check().unwrap_or(false)
}

/// Whether every page of a Matter database is sound.
pub fn healthy(path: &Path) -> bool {
    let check = || -> rusqlite::Result<bool> {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let ok: String = c.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        Ok(ok == "ok" && v > 0)
    };
    check().unwrap_or(false)
}

fn sidecars(p: &Path) -> [PathBuf; 2] {
    ["-wal", "-shm"].map(|s| PathBuf::from(format!("{}{s}", p.display())))
}

fn set_aside(db_path: &Path, why: &str) -> Result<()> {
    if db_path.exists() {
        let to = db_path.with_extension(format!("{why}-{}.db", now_ms()));
        std::fs::rename(db_path, &to).map_err(|e| Error::io(db_path, e))?;
        // The write-ahead log belongs to the file that was set aside.
        for (from, to) in sidecars(db_path).iter().zip(sidecars(&to)) {
            if from.exists() {
                std::fs::rename(from, to).map_err(|e| Error::io(from, e))?;
            }
        }
    }
    Ok(())
}

/// Replaces the database with a backup. The engine using it must be closed first.
/// The replaced database is kept next to it.
pub fn restore(db_path: &Path, name: &str) -> Result<()> {
    // Only names produced by `list` are accepted, so no other file can be chosen.
    let b = list(db_path)
        .into_iter()
        .find(|b| b.name == name)
        .ok_or_else(|| Error::Invalid("That backup no longer exists".into()))?;
    let from = dir(db_path).join(&b.name);
    if !healthy(&from) {
        return Err(Error::Invalid("That backup is damaged, so nothing was changed".into()));
    }
    let tmp = db_path.with_extension("restoring");
    std::fs::copy(&from, &tmp).map_err(|e| Error::io(&from, e))?;
    set_aside(db_path, "before-restore")?;
    std::fs::rename(&tmp, db_path).map_err(|e| Error::io(db_path, e))
}

/// Makes sure there is a usable database, and says what was done if there was not.
pub fn recover(db_path: &Path) -> Result<Option<String>> {
    let mark = damage_mark(db_path);
    if !db_path.exists() || (!mark.exists() && opens(db_path)) {
        return Ok(None);
    }
    set_aside(db_path, "damaged")?;
    let _ = std::fs::remove_file(mark);
    for b in list(db_path) {
        if restore(db_path, &b.name).is_ok() {
            return Ok(Some(
                "The database was damaged. Matter restored the latest backup and kept the damaged file.".into(),
            ));
        }
    }
    Ok(Some("The database was damaged and there was no backup. Matter started a new one and kept the damaged file. Add your folders again.".into()))
}
