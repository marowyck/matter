//! Backups of Matter's own database, and recovery when it is damaged.

use crate::{db, now_ms, Error, Result};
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

/// Writes a compact, consistent copy while the database stays in use.
pub fn create(db: &db::Db) -> Result<Backup> {
    let d = dir(db.path());
    std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    let at = now_ms();
    let name = format!("matter-{at}.db");
    let (tmp, file) = (d.join(format!("{name}.tmp")), d.join(&name));
    db.read(|c| {
        c.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
        Ok(())
    })?;
    std::fs::rename(&tmp, &file).map_err(|e| Error::io(&file, e))?;
    for old in list(db.path()).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(d.join(old.name));
    }
    let bytes = std::fs::metadata(&file).map_err(|e| Error::io(&file, e))?.len();
    Ok(Backup { name, at, bytes })
}

pub fn due(db_path: &Path) -> bool {
    list(db_path).first().is_none_or(|b| now_ms() - b.at > DAY_MS)
}

/// Whether the file is a sound Matter database.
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
    if !db_path.exists() || healthy(db_path) {
        return Ok(None);
    }
    set_aside(db_path, "damaged")?;
    for b in list(db_path) {
        if restore(db_path, &b.name).is_ok() {
            return Ok(Some(
                "The database was damaged. Matter restored the latest backup and kept the damaged file.".into(),
            ));
        }
    }
    Ok(Some("The database was damaged and there was no backup. Matter started a new one and kept the damaged file. Add your folders again.".into()))
}
