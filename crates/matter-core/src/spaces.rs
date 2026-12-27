//! Virtual spaces. Membership is a row in the database; files never move.

use crate::{now_ms, query, Error, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub color: String,
    pub created_at: i64,
    pub last_accessed_at: Option<i64>,
    pub objects: i64,
    pub bytes: i64,
    pub mix: Vec<(String, i64)>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpaceInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub icon: String,
    pub color: String,
}

pub fn list(c: &Connection) -> Result<Vec<Space>> {
    let mut v = c
        .prepare_cached(
            "SELECT s.id, s.name, s.description, s.icon, s.color, s.created_at, s.last_accessed_at, count(o.id), coalesce(sum(o.size), 0)
             FROM spaces s LEFT JOIN space_objects x ON x.space_id = s.id
             LEFT JOIN objects o ON o.id = x.object_id AND o.deleted_at IS NULL
             GROUP BY s.id ORDER BY coalesce(s.last_accessed_at, s.created_at) DESC",
        )?
        .query_map([], |r| {
            Ok(Space {
                id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, icon: r.get(3)?, color: r.get(4)?, created_at: r.get(5)?,
                last_accessed_at: r.get(6)?, objects: r.get(7)?, bytes: r.get(8)?, mix: vec![],
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut mix = c.prepare_cached(
        "SELECT o.category, count(*) FROM space_objects x JOIN objects o ON o.id = x.object_id
         WHERE x.space_id = ?1 AND o.deleted_at IS NULL GROUP BY 1 ORDER BY 2 DESC",
    )?;
    for s in &mut v {
        s.mix = mix.query_map([s.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(v)
}

/// Creates a space, or updates it when `id` is given.
pub fn save(c: &Connection, id: Option<i64>, s: &SpaceInput) -> Result<i64> {
    let name = s.name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("A space needs a name".into()));
    }
    let taken: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM spaces WHERE name = ?1 COLLATE NOCASE AND id IS NOT ?2)",
        params![name, id],
        |r| r.get(0),
    )?;
    if taken {
        return Err(Error::Invalid(format!("There is already a space called {name}")));
    }
    match id {
        Some(id) => {
            c.execute(
                "UPDATE spaces SET name = ?2, description = ?3, icon = ?4, color = ?5 WHERE id = ?1",
                params![id, name, s.description.trim(), s.icon, s.color],
            )?;
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO spaces(name, description, icon, color, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, s.description.trim(), s.icon, s.color, now_ms()],
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn delete(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM spaces WHERE id = ?1", [id])?;
    Ok(())
}

pub fn touch(c: &Connection, id: i64) -> Result<()> {
    c.execute("UPDATE spaces SET last_accessed_at = ?2 WHERE id = ?1", [id, now_ms()])?;
    Ok(())
}

pub fn add(c: &Connection, id: i64, objects: &[i64]) -> Result<()> {
    for o in objects {
        query::get(c, *o)?;
        c.execute(
            "INSERT INTO space_objects(space_id, object_id, added_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            params![id, o, now_ms()],
        )?;
    }
    Ok(())
}

pub fn remove(c: &Connection, id: i64, objects: &[i64]) -> Result<()> {
    for o in objects {
        c.execute("DELETE FROM space_objects WHERE space_id = ?1 AND object_id = ?2", [id, *o])?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Related {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub shared: i64,
    pub links: i64,
}

/// Other spaces that share objects with this one, or whose objects connect to its objects.
pub fn related(c: &Connection, id: i64) -> Result<Vec<Related>> {
    let mut st = c.prepare_cached(
        "WITH mine AS (SELECT object_id id FROM space_objects WHERE space_id = ?1),
              near AS (SELECT target_id id FROM relationships WHERE type <> 'belongs_to' AND source_id IN mine
                       UNION ALL SELECT source_id FROM relationships WHERE type <> 'belongs_to' AND target_id IN mine)
         SELECT s.id, s.name, s.color,
                (SELECT count(*) FROM space_objects x WHERE x.space_id = s.id AND x.object_id IN mine) a,
                (SELECT count(*) FROM space_objects x JOIN near n ON n.id = x.object_id WHERE x.space_id = s.id AND x.object_id NOT IN mine) b
         FROM spaces s WHERE s.id <> ?1 AND (a > 0 OR b > 0) ORDER BY a DESC, b DESC",
    )?;
    let v = st.query_map([id], |r| {
        Ok(Related { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, shared: r.get(3)?, links: r.get(4)? })
    })?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}
