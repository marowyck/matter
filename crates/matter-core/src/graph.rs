//! Small, meaningful parts of the graph. The whole graph is never loaded.

use crate::{
    filter::{self, Rule},
    query::{scope_sql, Scope},
    Result,
};
use rusqlite::{params, params_from_iter, types::Value, Connection, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub ext: String,
    pub size: i64,
    pub modified_at: Option<i64>,
    pub container: Option<i64>,
    /// Connections other than belonging to a container.
    pub degree: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Edge {
    pub id: i64,
    pub source: i64,
    pub target: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub confidence: f64,
    pub origin: String,
}

#[derive(Debug, Serialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// How many objects matched before the limit.
    pub total: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GraphQuery {
    #[serde(flatten)]
    pub scope: Scope,
    pub text: String,
    pub categories: Vec<String>,
    pub limit: u32,
}

const NODE: &str = "o.id, o.name, o.kind, o.category, o.ext, o.size, o.modified_at,
    (SELECT target_id FROM relationships b WHERE b.source_id = o.id AND b.type = 'belongs_to' ORDER BY b.confidence DESC LIMIT 1),
    (SELECT count(*) FROM relationships d WHERE (d.source_id = o.id OR d.target_id = o.id) AND d.type <> 'belongs_to')";

fn node(r: &Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        category: r.get(3)?,
        ext: r.get(4)?,
        size: r.get(5)?,
        modified_at: r.get(6)?,
        container: r.get(7)?,
        degree: r.get(8)?,
    })
}

/// A starting view: the best connected files of the largest containers, so no
/// single project crowds out the rest.
pub fn overview(c: &Connection, q: &GraphQuery) -> Result<Graph> {
    let (mut cond, mut args) = scope_sql(c, &q.scope)?;
    let mut rules: Vec<Rule> = filter::parse(&q.text);
    rules.retain(|r| r.field != "kind");
    let (t, a) = filter::compile(&rules, true)?;
    cond = format!("{cond} AND {t} AND o.kind = 'file'");
    args.extend(a);
    if !q.categories.is_empty() {
        cond.push_str(&format!(" AND o.category IN ({})", vec!["?"; q.categories.len()].join(",")));
        args.extend(q.categories.iter().map(|c| Value::from(c.clone())));
    }
    let total =
        c.query_row(&format!("SELECT count(*) FROM objects o WHERE {cond}"), params_from_iter(&args), |r| r.get(0))?;
    let limit = i64::from(q.limit.clamp(1, 400));
    args.push(limit.into());
    let ids: Vec<i64> = c
        .prepare(&format!(
            "WITH pick AS (
               SELECT o.id, o.modified_at m,
                 (SELECT target_id FROM relationships b WHERE b.source_id = o.id AND b.type = 'belongs_to' LIMIT 1) box,
                 (SELECT coalesce(sum(d.confidence), 0) FROM relationships d WHERE (d.source_id = o.id OR d.target_id = o.id) AND d.type <> 'belongs_to') w
               FROM objects o WHERE {cond}),
             ranked AS (SELECT id, w, m, row_number() OVER (PARTITION BY box ORDER BY w DESC, m DESC) place, count(*) OVER (PARTITION BY box) n FROM pick)
             SELECT id FROM ranked ORDER BY (place - 1) / 6, n DESC, w DESC, m DESC LIMIT ?"
        ))?
        .query_map(params_from_iter(&args), |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut g = induced(c, &ids)?;
    g.total = total;
    Ok(g)
}

/// The given objects, the containers they belong to, and every connection among them.
pub fn induced(c: &Connection, ids: &[i64]) -> Result<Graph> {
    let json = serde_json::to_string(ids).expect("numbers serialize");
    let nodes = c
        .prepare_cached(&format!(
            "WITH want AS (SELECT value id FROM json_each(?1)),
                  boxes AS (SELECT DISTINCT target_id id FROM relationships WHERE type = 'belongs_to' AND source_id IN (SELECT id FROM want))
             SELECT {NODE} FROM objects o WHERE o.id IN (SELECT id FROM want UNION SELECT id FROM boxes) AND o.deleted_at IS NULL"
        ))?
        .query_map([&json], node)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let all = serde_json::to_string(&nodes.iter().map(|n| n.id).collect::<Vec<_>>()).expect("numbers serialize");
    let edges = c
        .prepare_cached(
            "WITH want AS (SELECT value id FROM json_each(?1))
             SELECT id, source_id, target_id, type, confidence, origin FROM relationships
             WHERE source_id IN (SELECT id FROM want) AND target_id IN (SELECT id FROM want)",
        )?
        .query_map([all], |r| {
            Ok(Edge {
                id: r.get(0)?,
                source: r.get(1)?,
                target: r.get(2)?,
                kind: r.get(3)?,
                confidence: r.get(4)?,
                origin: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Graph { total: nodes.len() as i64, nodes, edges })
}

/// The strongest connections of one object, plus the connections between them.
pub fn neighbours(c: &Connection, id: i64, limit: u32) -> Result<Graph> {
    crate::query::get(c, id)?;
    let mut ids: Vec<i64> = c
        .prepare_cached(
            "SELECT o.id FROM relationships r JOIN objects o ON o.id = CASE WHEN r.source_id = ?1 THEN r.target_id ELSE r.source_id END
             WHERE (r.source_id = ?1 OR r.target_id = ?1) AND o.deleted_at IS NULL
             GROUP BY o.id ORDER BY max(r.type <> 'belongs_to') DESC, max(r.confidence) DESC, o.modified_at DESC LIMIT ?2",
        )?
        .query_map(params![id, limit.clamp(1, 100)], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    ids.push(id);
    induced(c, &ids)
}
