//! Read-side queries for the interface.

use crate::{
    filter::{self, Rule},
    relate, Error, Result,
};
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension, Row};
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

pub(crate) const COLUMNS: &str =
    "o.id, o.root_id, o.kind, o.path, o.parent, o.name, o.ext, o.mime, o.category, o.size, o.created_at,
    o.modified_at, o.indexed_at, o.hash, o.extraction_status, o.description";

pub(crate) fn object(r: &Row) -> rusqlite::Result<Object> {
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

pub(crate) fn missing(e: rusqlite::Error, id: i64) -> Error {
    match e {
        rusqlite::Error::QueryReturnedNoRows => Error::NotFound(id),
        e => e.into(),
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    /// Name matches first, then most recent.
    #[default]
    Relevance,
    Name,
    Size,
    Created,
    Modified,
    Indexed,
}

/// Which objects to consider before any rule applies.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Scope {
    pub space_id: Option<i64>,
    pub collection_id: Option<i64>,
    pub root_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListQuery {
    /// Search syntax, as typed by the user.
    pub text: String,
    pub rules: Vec<Rule>,
    pub any_rule: bool,
    #[serde(flatten)]
    pub scope: Scope,
    pub include_folders: bool,
    pub sort: Sort,
    pub ascending: bool,
    pub snippets: bool,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Serialize)]
pub struct Item {
    #[serde(flatten)]
    pub object: Object,
    /// Text around the match, with matches between U+0002 and U+0003.
    pub snippet: Option<String>,
    pub connections: i64,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Item>,
    pub total: i64,
    pub words: Vec<String>,
}

/// Condition for a scope, with smart collections expanded into their rules.
pub(crate) fn scope_sql(c: &Connection, s: &Scope) -> Result<(String, Vec<Value>)> {
    let mut cond = vec!["o.deleted_at IS NULL".to_string()];
    let mut args: Vec<Value> = Vec::new();
    if let Some(id) = s.root_id {
        cond.push("o.root_id = ?".into());
        args.push(id.into());
    }
    let mut space = s.space_id;
    if let Some(id) = s.collection_id {
        let k = crate::collections::get(c, id)?;
        if k.kind == "smart" {
            let (t, a) = filter::compile(&k.rules, k.match_all)?;
            cond.push(t);
            args.extend(a);
            space = space.or(k.space_id);
        } else {
            cond.push("o.id IN (SELECT object_id FROM collection_objects WHERE collection_id = ?)".into());
            args.push(id.into());
        }
    }
    if let Some(id) = space {
        cond.push("o.id IN (SELECT object_id FROM space_objects WHERE space_id = ?)".into());
        args.push(id.into());
    }
    Ok((cond.join(" AND "), args))
}

pub fn list(c: &Connection, q: &ListQuery) -> Result<Page> {
    let (mut cond, mut args) = scope_sql(c, &q.scope)?;
    let typed = filter::parse(&q.text);
    let asks_kind = typed.iter().chain(&q.rules).any(|r| r.field == "kind");
    if !q.include_folders && !asks_kind {
        cond.push_str(" AND o.kind = 'file'");
    }
    for (rules, all) in [(&typed, true), (&q.rules, !q.any_rule)] {
        let (t, a) = filter::compile(rules, all)?;
        cond = format!("{cond} AND {t}");
        args.extend(a);
    }
    let total =
        c.query_row(&format!("SELECT count(*) FROM objects o WHERE {cond}"), params_from_iter(&args), |r| r.get(0))?;

    let words = filter::words(&typed);
    let dir = if q.ascending { "ASC" } else { "DESC" };
    let order = match q.sort {
        Sort::Relevance => match words.first() {
            Some(w) => {
                args.push(w.to_lowercase().into());
                "instr(lower(o.name), ?) = 0, o.modified_at DESC".to_string()
            }
            None => "o.modified_at DESC".into(),
        },
        Sort::Name => format!("o.name COLLATE NOCASE {dir}"),
        Sort::Size => format!("o.size {dir}"),
        Sort::Created => format!("o.created_at {dir}"),
        Sort::Modified => format!("o.modified_at {dir}"),
        Sort::Indexed => format!("o.indexed_at {dir}"),
    };
    args.push(i64::from(q.limit.clamp(1, 500)).into());
    args.push(i64::from(q.offset).into());
    let mut st = c.prepare(&format!(
        "SELECT {COLUMNS}, (SELECT count(*) FROM relationships r WHERE (r.source_id = o.id OR r.target_id = o.id) AND r.type <> 'belongs_to')
         FROM objects o WHERE {cond} ORDER BY {order}, o.id DESC LIMIT ? OFFSET ?"
    ))?;
    let mut items = st
        .query_map(params_from_iter(&args), |r| {
            Ok(Item { object: object(r)?, snippet: None, connections: r.get(16)? })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if q.snippets {
        let phrases: Vec<String> = typed
            .iter()
            .filter(|r| matches!(r.field.as_str(), "any" | "content") && r.operator != "not")
            .filter_map(|r| filter::phrase(&r.value))
            .collect();
        if !phrases.is_empty() {
            let m = phrases.join(" OR ");
            let mut st = c.prepare(
                "SELECT snippet(content_fts, 0, char(2), char(3), '…', 18) FROM content_fts WHERE content_fts MATCH ?1 AND rowid = ?2",
            )?;
            for i in &mut items {
                i.snippet = st.query_row(params![m, i.object.id], |r| r.get(0)).optional()?;
            }
        }
    }
    Ok(Page { items, total, words })
}

pub fn get(c: &Connection, id: i64) -> Result<Object> {
    c.query_row(&format!("SELECT {COLUMNS} FROM objects o WHERE o.id = ?1 AND o.deleted_at IS NULL"), [id], object)
        .map_err(|e| missing(e, id))
}

#[derive(Debug, Serialize)]
pub struct EvidenceRow {
    pub strategy: String,
    pub detail: String,
    pub weight: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: i64,
    /// Whether the inspected object is the source.
    pub outgoing: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub confidence: f64,
    pub method: String,
    pub origin: String,
    pub accepted: bool,
    pub created_at: i64,
    pub other: Object,
    pub evidence: Vec<EvidenceRow>,
}

#[derive(Debug, Serialize)]
pub struct Named {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Event {
    pub kind: String,
    pub detail: Option<String>,
    pub at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub object: Object,
    pub metadata: Vec<(String, String)>,
    pub preview: Option<String>,
    pub truncated: bool,
    pub keywords: Vec<(String, i64)>,
    pub tags: Vec<Named>,
    pub spaces: Vec<Named>,
    pub collections: Vec<Named>,
    pub connections: Vec<Link>,
    pub total_connections: i64,
    pub contents: i64,
    pub events: Vec<Event>,
}

pub const MAX_CONNECTIONS: i64 = 60;

pub fn detail(c: &Connection, id: i64) -> Result<Detail> {
    let object_ = get(c, id)?;
    let named = |sql: &str| -> Result<Vec<Named>> {
        let mut st = c.prepare_cached(sql)?;
        let v = st.query_map([id], |r| Ok(Named { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?;
        Ok(v.collect::<rusqlite::Result<_>>()?)
    };
    let text: Option<(String, bool)> = c
        .query_row("SELECT substr(text, 1, 4000), truncated OR length(text) > 4000 FROM extracted_content WHERE object_id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    Ok(Detail {
        metadata: c
            .prepare_cached("SELECT key, value FROM object_metadata WHERE object_id = ?1 ORDER BY key")?
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?,
        truncated: text.as_ref().is_some_and(|t| t.1),
        preview: text.map(|t| t.0).filter(|t| !t.trim().is_empty()),
        keywords: relate::keywords(c, id, 8)?,
        tags: named("SELECT t.id, t.name, t.color FROM tags t JOIN object_tags x ON x.tag_id = t.id WHERE x.object_id = ?1 ORDER BY t.name")?,
        spaces: named("SELECT s.id, s.name, s.color FROM spaces s JOIN space_objects x ON x.space_id = s.id WHERE x.object_id = ?1 ORDER BY s.name")?,
        collections: named("SELECT k.id, k.name, NULL FROM collections k JOIN collection_objects x ON x.collection_id = k.id WHERE x.object_id = ?1 ORDER BY k.name")?,
        connections: connections(c, id)?,
        total_connections: c.query_row(
            "SELECT count(*) FROM relationships WHERE source_id = ?1 OR (target_id = ?1 AND type <> 'belongs_to')", [id], |r| r.get(0))?,
        contents: c.query_row(
            "SELECT count(*) FROM relationships r JOIN objects o ON o.id = r.source_id
             WHERE r.target_id = ?1 AND r.type = 'belongs_to' AND o.deleted_at IS NULL", [id], |r| r.get(0))?,
        events: c
            .prepare_cached("SELECT kind, detail, at FROM object_events WHERE object_id = ?1 ORDER BY id DESC LIMIT 200")?
            .query_map([id], |r| Ok(Event { kind: r.get(0)?, detail: r.get(1)?, at: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?,
        object: object_,
    })
}

fn connections(c: &Connection, id: i64) -> Result<Vec<Link>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {COLUMNS}, r.id, r.source_id = ?1, r.type, r.confidence, r.method, r.origin, r.created_at,
                EXISTS(SELECT 1 FROM relationship_decisions d WHERE d.source_id = r.source_id AND d.target_id = r.target_id
                       AND d.type = r.type AND d.decision = 'accepted')
         FROM relationships r JOIN objects o ON o.id = CASE WHEN r.source_id = ?1 THEN r.target_id ELSE r.source_id END
         WHERE (r.source_id = ?1 OR r.target_id = ?1) AND o.deleted_at IS NULL
         ORDER BY r.origin = 'user' DESC, r.type = 'belongs_to', r.confidence DESC, r.id LIMIT ?2"
    ))?;
    let mut v = st
        .query_map([id, MAX_CONNECTIONS], |r| {
            Ok(Link {
                other: object(r)?,
                id: r.get(16)?,
                outgoing: r.get(17)?,
                kind: r.get(18)?,
                confidence: r.get(19)?,
                method: r.get(20)?,
                origin: r.get(21)?,
                created_at: r.get(22)?,
                accepted: r.get(23)?,
                evidence: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut ev = c.prepare_cached(
        "SELECT strategy, detail, weight FROM relationship_evidence WHERE relationship_id = ?1 ORDER BY weight DESC",
    )?;
    for x in &mut v {
        x.evidence = ev
            .query_map([x.id], |r| Ok(EvidenceRow { strategy: r.get(0)?, detail: r.get(1)?, weight: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
    }
    Ok(v)
}

#[derive(Debug, Serialize)]
pub struct Count {
    pub key: String,
    pub files: i64,
    pub bytes: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub files: i64,
    pub bytes: i64,
    pub modified_at: Option<i64>,
    /// File counts by category, largest first.
    pub mix: Vec<(String, i64)>,
    /// Its best connected files: id, name and category.
    pub top: Vec<(i64, String, String)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub files: i64,
    pub bytes: i64,
    pub connections: i64,
    pub places: i64,
    pub duplicate_bytes: i64,
    pub categories: Vec<Count>,
    pub types: Vec<(String, i64)>,
    pub containers: Vec<Place>,
}

pub fn overview(c: &Connection) -> Result<Overview> {
    let (files, bytes) = c.query_row(
        "SELECT count(*), coalesce(sum(size), 0) FROM objects WHERE kind = 'file' AND deleted_at IS NULL",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let categories = c
        .prepare_cached("SELECT category, count(*), sum(size) FROM objects WHERE kind = 'file' AND deleted_at IS NULL GROUP BY category ORDER BY count(*) DESC")?
        .query_map([], |r| Ok(Count { key: r.get(0)?, files: r.get(1)?, bytes: r.get(2)? }))?
        .collect::<rusqlite::Result<_>>()?;
    let types = c
        .prepare_cached("SELECT type, count(*) FROM relationships GROUP BY type ORDER BY count(*) DESC")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, i64)>>>()?;
    let mut containers = c
        .prepare_cached(
            "SELECT p.id, p.name, p.kind, p.path, count(*) n, sum(o.size), max(o.modified_at)
             FROM relationships r JOIN objects o ON o.id = r.source_id JOIN objects p ON p.id = r.target_id
             WHERE r.type = 'belongs_to' AND o.kind = 'file' AND o.deleted_at IS NULL AND p.deleted_at IS NULL
             GROUP BY p.id ORDER BY n DESC LIMIT 24",
        )?
        .query_map([], |r| {
            Ok(Place {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                path: r.get(3)?,
                files: r.get(4)?,
                bytes: r.get(5)?,
                modified_at: r.get(6)?,
                mix: vec![],
                top: vec![],
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut top = c.prepare_cached(
        "SELECT o.id, o.name, o.category FROM relationships r JOIN objects o ON o.id = r.source_id
         WHERE r.target_id = ?1 AND r.type = 'belongs_to' AND o.kind = 'file' AND o.deleted_at IS NULL
         ORDER BY (SELECT count(*) FROM relationships d WHERE (d.source_id = o.id OR d.target_id = o.id) AND d.type <> 'belongs_to') DESC,
                  o.modified_at DESC LIMIT 16",
    )?;
    let mut mix = c.prepare_cached(
        "SELECT o.category, count(*) FROM relationships r JOIN objects o ON o.id = r.source_id
         WHERE r.target_id = ?1 AND r.type = 'belongs_to' AND o.kind = 'file' AND o.deleted_at IS NULL GROUP BY 1 ORDER BY 2 DESC",
    )?;
    for p in &mut containers {
        p.top = top.query_map([p.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        p.mix = mix.query_map([p.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(Overview {
        files,
        bytes,
        connections: types.iter().map(|t| t.1).sum(),
        places: c.query_row("SELECT count(*) FROM indexing_roots", [], |r| r.get(0))?,
        duplicate_bytes: c.query_row(
            "SELECT coalesce(sum(o.size), 0) FROM objects o WHERE o.deleted_at IS NULL
             AND o.id IN (SELECT source_id FROM relationships WHERE type = 'duplicate_of')",
            [],
            |r| r.get(0),
        )?,
        categories,
        types,
        containers,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub object_id: Option<i64>,
    pub path: String,
    pub stage: String,
    pub message: String,
    pub occurred_at: i64,
}

pub fn failures(c: &Connection) -> Result<Vec<Failure>> {
    let mut st = c.prepare_cached(
        "SELECT object_id, path, stage, message, occurred_at FROM indexing_errors ORDER BY occurred_at DESC LIMIT 500",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Failure {
            object_id: r.get(0)?,
            path: r.get(1)?,
            stage: r.get(2)?,
            message: r.get(3)?,
            occurred_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How many files ended in each extraction state.
pub fn extraction(c: &Connection) -> Result<Vec<Count>> {
    let mut st = c.prepare_cached(
        "SELECT extraction_status, count(*), sum(size) FROM objects WHERE kind = 'file' AND deleted_at IS NULL GROUP BY 1 ORDER BY 2 DESC",
    )?;
    let rows = st.query_map([], |r| Ok(Count { key: r.get(0)?, files: r.get(1)?, bytes: r.get(2)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
