//! Read-side queries for the interface.

use crate::{Error, Result};
use rusqlite::{types::Value, Connection, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Object {
    pub id: i64,
    pub root_id: i64,
    pub kind: String,
    pub path: String,
    pub parent: String,
    pub name: String,
    pub ext: String,
    pub mime: Option<String>,
    pub category: String,
    pub size: i64,
    pub created_at: Option<i64>,
    pub modified_at: Option<i64>,
    pub indexed_at: i64,
    pub hash: Option<String>,
    pub extraction_status: String,
    pub description: Option<String>,
}

const COLUMNS: &str =
    "o.id, o.root_id, o.kind, o.path, o.parent, o.name, o.ext, o.mime, o.category, o.size, o.created_at,
    o.modified_at, o.indexed_at, o.hash, o.extraction_status, o.description";

fn object(r: &Row) -> rusqlite::Result<Object> {
    Ok(Object {
        id: r.get(0)?,
        root_id: r.get(1)?,
        kind: r.get(2)?,
        path: r.get(3)?,
        parent: r.get(4)?,
        name: r.get(5)?,
        ext: r.get(6)?,
        mime: r.get(7)?,
        category: r.get(8)?,
        size: r.get(9)?,
        created_at: r.get(10)?,
        modified_at: r.get(11)?,
        indexed_at: r.get(12)?,
        hash: r.get(13)?,
        extraction_status: r.get(14)?,
        description: r.get(15)?,
    })
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    Name,
    Size,
    Created,
    #[default]
    Modified,
    Indexed,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListQuery {
    pub text: String,
    pub root_id: Option<i64>,
    pub category: Option<String>,
    pub ext: Option<String>,
    pub include_folders: bool,
    pub sort: Sort,
    pub ascending: bool,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Object>,
    pub total: i64,
}

pub fn list(c: &Connection, q: &ListQuery) -> Result<Page> {
    let mut cond = vec!["o.deleted_at IS NULL".to_string()];
    let mut args: Vec<Value> = Vec::new();
    if !q.include_folders {
        cond.push("o.kind = 'file'".into());
    }
    if let Some(v) = q.root_id {
        cond.push("o.root_id = ?".into());
        args.push(v.into());
    }
    if let Some(v) = &q.category {
        cond.push("o.category = ?".into());
        args.push(v.clone().into());
    }
    if let Some(v) = &q.ext {
        cond.push("o.ext = ?".into());
        args.push(v.to_lowercase().into());
    }
    // Every word must appear in the name. The trigram index needs three characters or more.
    let (long, short): (Vec<&str>, Vec<&str>) = q.text.split_whitespace().partition(|w| w.chars().count() >= 3);
    if !long.is_empty() {
        cond.push("o.id IN (SELECT rowid FROM names_fts WHERE names_fts MATCH ?)".into());
        args.push(
            long.iter().map(|w| format!("\"{}\"", w.replace('"', "\"\""))).collect::<Vec<_>>().join(" AND ").into(),
        );
    }
    for w in short {
        cond.push("o.name LIKE ? ESCAPE '\\'".into());
        args.push(format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into());
    }
    let cond = cond.join(" AND ");
    let total =
        c.query_row(&format!("SELECT count(*) FROM objects o WHERE {cond}"), rusqlite::params_from_iter(&args), |r| {
            r.get(0)
        })?;

    let col = match q.sort {
        Sort::Name => "o.name COLLATE NOCASE",
        Sort::Size => "o.size",
        Sort::Created => "o.created_at",
        Sort::Modified => "o.modified_at",
        Sort::Indexed => "o.indexed_at",
    };
    let dir = if q.ascending { "ASC" } else { "DESC" };
    args.push(i64::from(q.limit.clamp(1, 500)).into());
    args.push(i64::from(q.offset).into());
    let mut st = c.prepare(&format!(
        "SELECT {COLUMNS} FROM objects o WHERE {cond} ORDER BY {col} {dir}, o.id {dir} LIMIT ? OFFSET ?"
    ))?;
    let items = st.query_map(rusqlite::params_from_iter(&args), object)?.collect::<rusqlite::Result<_>>()?;
    Ok(Page { items, total })
}

pub fn get(c: &Connection, id: i64) -> Result<Object> {
    c.query_row(&format!("SELECT {COLUMNS} FROM objects o WHERE o.id = ?1 AND o.deleted_at IS NULL"), [id], object)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Error::NotFound(id),
            e => e.into(),
        })
}

#[derive(Debug, Serialize)]
pub struct CategoryCount {
    pub category: String,
    pub files: i64,
    pub bytes: i64,
}

pub fn categories(c: &Connection) -> Result<Vec<CategoryCount>> {
    let mut st = c.prepare_cached(
        "SELECT category, count(*), sum(size) FROM objects WHERE kind = 'file' AND deleted_at IS NULL
         GROUP BY category ORDER BY count(*) DESC",
    )?;
    let rows = st.query_map([], |r| Ok(CategoryCount { category: r.get(0)?, files: r.get(1)?, bytes: r.get(2)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub path: String,
    pub stage: String,
    pub message: String,
    pub occurred_at: i64,
}

pub fn failures(c: &Connection) -> Result<Vec<Failure>> {
    let mut st = c.prepare_cached(
        "SELECT path, stage, message, occurred_at FROM indexing_errors ORDER BY occurred_at DESC LIMIT 500",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Failure { path: r.get(0)?, stage: r.get(1)?, message: r.get(2)?, occurred_at: r.get(3)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
