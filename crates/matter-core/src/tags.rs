//! Reusable user tags.

use crate::{query, Error, Result};
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
    pub objects: i64,
}

pub fn list(c: &Connection) -> Result<Vec<Tag>> {
    let mut st = c.prepare_cached(
        "SELECT t.id, t.name, t.color, count(o.id) FROM tags t LEFT JOIN object_tags x ON x.tag_id = t.id
         LEFT JOIN objects o ON o.id = x.object_id AND o.deleted_at IS NULL GROUP BY t.id ORDER BY t.name",
    )?;
    let v = st.query_map([], |r| Ok(Tag { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, objects: r.get(3)? }))?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}

fn clean(name: &str) -> Result<&str> {
    let n = name.trim().trim_start_matches('#');
    if n.is_empty() || n.chars().count() > 60 {
        return Err(Error::Invalid("A tag needs between 1 and 60 characters".into()));
    }
    Ok(n)
}

/// Adds a tag by name, creating it if it is new.
pub fn add(c: &Connection, object: i64, name: &str) -> Result<()> {
    query::get(c, object)?;
    let n = clean(name)?;
    c.execute("INSERT INTO tags(name) VALUES (?1) ON CONFLICT DO NOTHING", [n])?;
    c.execute(
        "INSERT INTO object_tags(object_id, tag_id) SELECT ?1, id FROM tags WHERE name = ?2 ON CONFLICT DO NOTHING",
        params![object, n],
    )?;
    Ok(())
}

pub fn remove(c: &Connection, object: i64, tag: i64) -> Result<()> {
    c.execute("DELETE FROM object_tags WHERE object_id = ?1 AND tag_id = ?2", [object, tag])?;
    Ok(())
}

pub fn rename(c: &Connection, id: i64, name: &str) -> Result<()> {
    let n = clean(name)?;
    let taken: bool =
        c.query_row("SELECT EXISTS(SELECT 1 FROM tags WHERE name = ?1 AND id <> ?2)", params![n, id], |r| r.get(0))?;
    if taken {
        return Err(Error::Invalid(format!("There is already a tag called {n}")));
    }
    c.execute("UPDATE tags SET name = ?2 WHERE id = ?1", params![id, n])?;
    Ok(())
}

pub fn delete(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM tags WHERE id = ?1", [id])?;
    Ok(())
}
