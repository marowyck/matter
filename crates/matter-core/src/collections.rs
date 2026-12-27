//! Manual collections hold chosen objects; smart collections hold rules.

use crate::{
    filter::{self, Rule},
    now_ms, query, Error, Result,
};
use rusqlite::{params, params_from_iter, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: i64,
    pub space_id: Option<i64>,
    pub name: String,
    pub kind: String,
    pub match_all: bool,
    pub created_at: i64,
    pub rules: Vec<Rule>,
    pub objects: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionInput {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub space_id: Option<i64>,
    #[serde(default = "yes")]
    pub match_all: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

fn yes() -> bool {
    true
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: r.get(0)?,
        space_id: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        match_all: r.get(4)?,
        created_at: r.get(5)?,
        rules: vec![],
        objects: 0,
        bytes: 0,
    })
}

const COLS: &str = "id, space_id, name, kind, match_all, created_at";

pub fn get(c: &Connection, id: i64) -> Result<Collection> {
    let mut k = c
        .query_row(&format!("SELECT {COLS} FROM collections WHERE id = ?1"), [id], row)
        .map_err(|_| Error::Invalid("That collection no longer exists".into()))?;
    k.rules = rules(c, id)?;
    Ok(k)
}

fn rules(c: &Connection, id: i64) -> Result<Vec<Rule>> {
    let mut st =
        c.prepare_cached("SELECT field, operator, value FROM collection_rules WHERE collection_id = ?1 ORDER BY id")?;
    let v = st.query_map([id], |r| Ok(Rule { field: r.get(0)?, operator: r.get(1)?, value: r.get(2)? }))?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}

pub fn list(c: &Connection, space: Option<i64>) -> Result<Vec<Collection>> {
    let mut v = c
        .prepare_cached(&format!(
            "SELECT {COLS} FROM collections WHERE ?1 IS NULL OR space_id = ?1 ORDER BY name COLLATE NOCASE"
        ))?
        .query_map([space], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for k in &mut v {
        k.rules = rules(c, k.id)?;
        let (cond, args) = query::scope_sql(c, &query::Scope { collection_id: Some(k.id), ..Default::default() })?;
        (k.objects, k.bytes) = c.query_row(
            &format!("SELECT count(*), coalesce(sum(o.size), 0) FROM objects o WHERE {cond} AND o.kind = 'file'"),
            params_from_iter(args),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
    }
    Ok(v)
}

pub fn save(c: &Connection, id: Option<i64>, k: &CollectionInput) -> Result<i64> {
    let name = k.name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("A collection needs a name".into()));
    }
    match k.kind.as_str() {
        "smart" if k.rules.is_empty() => return Err(Error::Invalid("Add at least one rule".into())),
        "smart" => drop(filter::compile(&k.rules, k.match_all)?),
        "manual" if !k.rules.is_empty() => return Err(Error::Invalid("A manual collection has no rules".into())),
        "manual" => {}
        _ => return Err(Error::Invalid("Unknown kind of collection".into())),
    }
    let id = match id {
        Some(id) => {
            c.execute(
                "UPDATE collections SET name = ?2, match_all = ?3 WHERE id = ?1 AND kind = ?4",
                params![id, name, k.match_all, k.kind],
            )?;
            c.execute("DELETE FROM collection_rules WHERE collection_id = ?1", [id])?;
            id
        }
        None => {
            c.execute(
                "INSERT INTO collections(space_id, name, kind, match_all, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![k.space_id, name, k.kind, k.match_all, now_ms()],
            )?;
            c.last_insert_rowid()
        }
    };
    for r in &k.rules {
        c.execute(
            "INSERT INTO collection_rules(collection_id, field, operator, value) VALUES (?1, ?2, ?3, ?4)",
            params![id, r.field, r.operator, r.value.trim()],
        )?;
    }
    Ok(id)
}

pub fn delete(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM collections WHERE id = ?1", [id])?;
    Ok(())
}

pub fn add(c: &Connection, id: i64, objects: &[i64]) -> Result<()> {
    if get(c, id)?.kind != "manual" {
        return Err(Error::Invalid("A smart collection is filled by its rules".into()));
    }
    for o in objects {
        query::get(c, *o)?;
        c.execute("INSERT INTO collection_objects(collection_id, object_id, added_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![id, o, now_ms()])?;
    }
    Ok(())
}

pub fn remove(c: &Connection, id: i64, objects: &[i64]) -> Result<()> {
    for o in objects {
        c.execute("DELETE FROM collection_objects WHERE collection_id = ?1 AND object_id = ?2", [id, *o])?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub name: String,
    pub rules: Vec<Rule>,
    pub objects: i64,
}

/// Collections worth creating, offered only when they would hold something and do not exist yet.
pub fn suggestions(c: &Connection) -> Result<Vec<Suggestion>> {
    let r = Rule::new;
    let mut ideas = vec![
        ("PDFs modified this month".to_string(), vec![r("type", "is", "pdf"), r("modified", "is", "this-month")]),
        ("Source code in repositories".into(), vec![r("category", "is", "code"), r("container", "is", "*")]),
        ("Images larger than 5 MB".into(), vec![r("category", "is", "image"), r("size", "gt", "5mb")]),
        ("Created in the last 7 days".into(), vec![r("created", "is", "last-7-days")]),
        ("Files larger than 100 MB".into(), vec![r("size", "gt", "100mb")]),
        ("Spreadsheets and presentations".into(), vec![r("type", "is", "xlsx,xls,csv,pptx,ppt")]),
    ];
    // The most widespread meaningful term says something about this particular computer.
    let term: Option<String> = c
        .query_row(
            "SELECT term FROM object_terms WHERE term NOT LIKE '%:%' AND length(term) > 5 GROUP BY term
             HAVING count(*) BETWEEN 4 AND 200 ORDER BY count(*) DESC, sum(count) DESC LIMIT 1",
            [],
            |x| x.get(0),
        )
        .ok();
    if let Some(t) = term {
        ideas
            .push((format!("Documents containing {t}"), vec![r("category", "is", "document"), r("content", "is", &t)]));
    }
    let existing: Vec<Vec<Rule>> = list(c, None)?.into_iter().map(|k| k.rules).collect();
    let mut out = Vec::new();
    for (name, rules) in ideas {
        if existing.contains(&rules) {
            continue;
        }
        let (cond, args) = filter::compile(&rules, true)?;
        let n: i64 = c.query_row(
            &format!("SELECT count(*) FROM objects o WHERE o.deleted_at IS NULL AND o.kind = 'file' AND {cond}"),
            params_from_iter(args),
            |x| x.get(0),
        )?;
        if n > 1 {
            out.push(Suggestion { name, rules, objects: n });
        }
    }
    Ok(out)
}
