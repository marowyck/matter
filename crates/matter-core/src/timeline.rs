//! What happened when, from dates the filesystem reports and events Matter recorded.

use crate::{query::scope_sql, query::Scope, Result};
use rusqlite::{params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TimelineQuery {
    pub from: i64,
    pub to: i64,
    #[serde(flatten)]
    pub scope: Scope,
    pub object_id: Option<i64>,
    /// Empty means all kinds.
    pub kinds: Vec<String>,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Serialize)]
pub struct Bucket {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    pub kind: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub at: i64,
    pub kind: String,
    pub object_id: i64,
    pub name: String,
    pub category: String,
    pub ext: String,
    pub detail: Option<String>,
}

pub const KINDS: &[&str] = &["created", "modified", "indexed", "moved", "restored", "connected", "linked", "organized"];

/// Every source of dated facts, as rows of (at, kind, object, detail).
const FACTS: &str = "
    SELECT created_at at, 'created' kind, id object_id, NULL detail FROM objects WHERE kind = 'file' AND created_at >= ?1 AND created_at < ?2
    UNION ALL
    SELECT modified_at, 'modified', id, NULL FROM objects WHERE kind = 'file' AND modified_at >= ?1 AND modified_at < ?2
    UNION ALL
    SELECT at, kind, object_id, detail FROM object_events WHERE at >= ?1 AND at < ?2 AND kind IN ('indexed','moved','restored')
    UNION ALL
    SELECT r.created_at, CASE r.origin WHEN 'user' THEN 'linked' ELSE 'connected' END, r.source_id, t.name
      FROM relationships r JOIN objects t ON t.id = r.target_id
      WHERE r.type <> 'belongs_to' AND r.created_at >= ?1 AND r.created_at < ?2
    UNION ALL
    SELECT x.added_at, 'organized', x.object_id, s.name FROM space_objects x JOIN spaces s ON s.id = x.space_id
      WHERE x.added_at >= ?1 AND x.added_at < ?2";

fn conditions(c: &Connection, q: &TimelineQuery) -> Result<(String, Vec<Value>)> {
    let (mut cond, extra) = scope_sql(c, &q.scope)?;
    let mut args: Vec<Value> = vec![q.from.into(), q.to.into()];
    args.extend(extra);
    if let Some(id) = q.object_id {
        cond.push_str(" AND o.id = ?");
        args.push(id.into());
    }
    if !q.kinds.is_empty() {
        cond.push_str(&format!(" AND f.kind IN ({})", vec!["?"; q.kinds.len()].join(",")));
        args.extend(q.kinds.iter().map(|k| Value::from(k.clone())));
    }
    Ok((cond, args))
}

pub fn buckets(c: &Connection, q: &TimelineQuery) -> Result<Vec<Bucket>> {
    let (cond, args) = conditions(c, q)?;
    let mut st = c.prepare(&format!(
        "SELECT date(f.at / 1000, 'unixepoch', 'localtime') day, f.kind, count(*)
         FROM ({FACTS}) f JOIN objects o ON o.id = f.object_id WHERE {cond} GROUP BY 1, 2 ORDER BY 1"
    ))?;
    let v =
        st.query_map(params_from_iter(args), |r| Ok(Bucket { day: r.get(0)?, kind: r.get(1)?, count: r.get(2)? }))?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}

pub fn entries(c: &Connection, q: &TimelineQuery) -> Result<Vec<Entry>> {
    let (cond, mut args) = conditions(c, q)?;
    args.push(i64::from(q.limit.clamp(1, 500)).into());
    args.push(i64::from(q.offset).into());
    let mut st = c.prepare(&format!(
        "SELECT f.at, f.kind, o.id, o.name, o.category, o.ext, f.detail
         FROM ({FACTS}) f JOIN objects o ON o.id = f.object_id WHERE {cond} ORDER BY f.at DESC, o.id LIMIT ? OFFSET ?"
    ))?;
    let v = st.query_map(params_from_iter(args), |r| {
        Ok(Entry {
            at: r.get(0)?,
            kind: r.get(1)?,
            object_id: r.get(2)?,
            name: r.get(3)?,
            category: r.get(4)?,
            ext: r.get(5)?,
            detail: r.get(6)?,
        })
    })?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}
