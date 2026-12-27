//! The relationship engine.
//!
//! Each strategy adds evidence with a weight between 0 and 1. Independent
//! evidence for the same pair and type combines as `1 - (1-a)(1-b)...`, so more
//! evidence never lowers confidence and certainty is only reached by facts.
//! Proximity in time is only ever added to a pair that has other evidence.

use crate::{analyze, now_ms, settings::Weights, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path, rc::Rc};

/// Types a user can choose. The engine itself only infers some of them.
pub const TYPES: &[&str] = &[
    "belongs_to",
    "references",
    "similar_to",
    "duplicate_of",
    "derived_from",
    "contains",
    "created_with",
    "modified_near",
    "related_to",
];
const MAX_SIMILAR: usize = 8;
const QUERY_TERMS: usize = 14;
const MIN_SHARED: usize = 3;
const MIN_COSINE: f64 = 0.22;
const NEAR_MS: i64 = 10 * 60 * 1000;

struct Obj {
    id: i64,
    kind: String,
    path: String,
    parent: String,
    name: String,
    ext: String,
    size: i64,
    modified: Option<i64>,
    created: Option<i64>,
    hash: Option<String>,
}

const OBJ: &str = "o.id, o.kind, o.path, o.parent, o.name, o.ext, o.size, o.modified_at, o.created_at, o.hash";

fn obj(r: &rusqlite::Row) -> rusqlite::Result<Obj> {
    Ok(Obj {
        id: r.get(0)?,
        kind: r.get(1)?,
        path: r.get(2)?,
        parent: r.get(3)?,
        name: r.get(4)?,
        ext: r.get(5)?,
        size: r.get(6)?,
        modified: r.get(7)?,
        created: r.get(8)?,
        hash: r.get(9)?,
    })
}

struct Evidence {
    strategy: &'static str,
    detail: String,
    weight: f64,
}

/// (source, target, type) to its evidence.
type Found = HashMap<(i64, i64, &'static str), Vec<Evidence>>;

fn add(f: &mut Found, s: i64, t: i64, kind: &'static str, strategy: &'static str, detail: String, weight: f64) {
    if s == t || weight <= 0.0 {
        return;
    }
    let v = f.entry((s, t, kind)).or_default();
    // One strategy counts once per pair: ten mentions are not ten independent facts.
    match v.iter_mut().find(|e| e.strategy == strategy) {
        Some(e) if e.weight >= weight => {}
        Some(e) => *e = Evidence { strategy, detail, weight },
        None => v.push(Evidence { strategy, detail, weight }),
    }
}

pub fn combine(weights: impl Iterator<Item = f64>) -> f64 {
    1.0 - weights.fold(1.0, |p, w| p * (1.0 - w.clamp(0.0, 1.0)))
}

/// A term with its TF-IDF weight and the number of files that contain it.
type Term = (String, f64, i64);

/// How common each term is, remembered between objects. Counting again for
/// every comparison would dominate the work on a large index.
pub struct Corpus {
    files: i64,
    frequency: HashMap<String, i64>,
    /// Files next to each other are compared with the same candidates.
    seen: HashMap<i64, Rc<Vec<Term>>>,
    served: usize,
}

impl Corpus {
    pub fn load(c: &Connection) -> Result<Self> {
        let files =
            c.query_row("SELECT count(*) FROM objects WHERE kind = 'file' AND deleted_at IS NULL", [], |r| r.get(0))?;
        Ok(Self { files, frequency: HashMap::new(), seen: HashMap::new(), served: 0 })
    }

    /// Old counts drift from the index, and the memory they take has a limit.
    pub fn is_stale(&self) -> bool {
        self.served >= 5_000 || self.frequency.len() >= 300_000
    }

    fn terms(&mut self, c: &Connection, id: i64) -> Result<Rc<Vec<Term>>> {
        if let Some(v) = self.seen.get(&id) {
            return Ok(v.clone());
        }
        let v = Rc::new(weighted(c, id, self)?);
        if self.seen.len() >= 4_000 {
            self.seen.clear();
        }
        self.seen.insert(id, v.clone());
        Ok(v)
    }

    fn of(&mut self, c: &Connection, term: &str) -> Result<i64> {
        if let Some(n) = self.frequency.get(term) {
            return Ok(*n);
        }
        let n = c
            .prepare_cached("SELECT count(*) FROM (SELECT 1 FROM object_terms WHERE term = ?1 LIMIT 1000)")?
            .query_row([term], |r| r.get(0))?;
        self.frequency.insert(term.to_owned(), n);
        Ok(n)
    }
}

/// Works out every inferred connection of one object and stores the difference.
pub fn relate(c: &Connection, id: i64, w: &Weights, corpus: &mut Corpus) -> Result<()> {
    corpus.served += 1;
    let o = c
        .prepare_cached(&format!("SELECT {OBJ} FROM objects o WHERE o.id = ?1 AND o.deleted_at IS NULL"))?
        .query_row([id], obj)
        .optional()?;
    if let Some(o) = o {
        let mut f = Found::new();
        structure(c, &o, w, &mut f)?;
        if o.kind == "file" {
            references(c, &o, w, &mut f)?;
            duplicates(c, &o, w, &mut f)?;
            versions(c, &o, w, &mut f)?;
            similar(c, &o, w, corpus, &mut f)?;
            near_in_time(c, &o, w, &mut f)?;
        }
        store(c, id, f)?;
    }
    c.prepare_cached("UPDATE objects SET relate_pending = 0 WHERE id = ?1")?.execute([id])?;
    Ok(())
}

/// Connects an object to the repository or project that encloses it, or else to its folder.
fn structure(c: &Connection, o: &Obj, w: &Weights, f: &mut Found) -> Result<()> {
    let mut st = c.prepare_cached("SELECT id, kind, name FROM objects WHERE path = ?1 AND deleted_at IS NULL")?;
    let mut folder: Option<(i64, String)> = None;
    for dir in Path::new(&o.path).ancestors().skip(1) {
        let row: Option<(i64, String, String)> =
            st.query_row([dir.to_string_lossy()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let Some((id, kind, name)) = row else { break };
        match kind.as_str() {
            "repository" => {
                add(f, o.id, id, "belongs_to", "repository", format!("Inside the Git repository {name}"), w.repository);
                return Ok(());
            }
            "project" => {
                add(f, o.id, id, "belongs_to", "project", format!("Inside the project {name}"), w.project);
                return Ok(());
            }
            _ => folder = folder.or(Some((id, name))),
        }
    }
    if let Some((id, name)) = folder {
        add(f, o.id, id, "belongs_to", "folder", format!("In the folder {name}"), w.folder);
    }
    Ok(())
}

fn container(c: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(c.prepare_cached(
        "SELECT target_id FROM relationships WHERE source_id = ?1 AND +type = 'belongs_to' AND origin = 'inferred'",
    )?
    .query_row([id], |r| r.get(0))
    .optional()?)
}

fn references(c: &Connection, o: &Obj, w: &Weights, f: &mut Found) -> Result<()> {
    let refs: Vec<(String, String, String)> = c
        .prepare_cached("SELECT how, raw, base FROM object_refs WHERE object_id = ?1")?
        .query_map([o.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (how, raw, base) in refs {
        if let Some((t, name)) = resolve(c, o, &how, &raw, &base)? {
            reference(f, o.id, t, &how, &name, w);
        }
    }
    // Files read earlier may mention this one, which did not exist for them then.
    let stem = o.name.rsplit_once('.').map_or(o.name.as_str(), |(s, _)| s);
    let mut names = vec![o.name.as_str(), stem];
    let folder = Path::new(&o.parent).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let module = format!("{folder}.rs");
    if matches!(stem, "index" | "mod" | "__init__") {
        names.extend([folder.as_str(), module.as_str()]);
    }
    let mut st = c.prepare_cached(&format!(
        "SELECT {OBJ}, x.how, x.raw, x.base FROM object_refs x JOIN objects o ON o.id = x.object_id
         WHERE x.base = ?1 AND o.id <> ?2 AND o.deleted_at IS NULL LIMIT 300"
    ))?;
    for n in names {
        let rows = st.query_map(params![n, o.id], |r| {
            Ok((obj(r)?, r.get::<_, String>(10)?, r.get::<_, String>(11)?, r.get::<_, String>(12)?))
        })?;
        for row in rows {
            let (src, how, raw, base) = row?;
            if let Some((t, name)) = resolve(c, &src, &how, &raw, &base)? {
                if t == o.id {
                    reference(f, src.id, t, &how, &name, w);
                }
            }
        }
    }
    Ok(())
}

fn reference(f: &mut Found, s: i64, t: i64, how: &str, name: &str, w: &Weights) {
    match how {
        "import" => add(f, s, t, "references", "import", format!("Imports {name}"), w.import),
        "link" => add(f, s, t, "references", "link", format!("Links to {name}"), w.link),
        _ => add(f, s, t, "references", "mention", format!("Mentions {name} by file name"), w.mention),
    }
}

/// Finds the object a reference points to. Ambiguous names resolve to nothing.
fn resolve(c: &Connection, src: &Obj, how: &str, raw: &str, base: &str) -> Result<Option<(i64, String)>> {
    let full = normalize(&format!("{}/{}", src.parent, raw));
    let mut tries = vec![full.clone()];
    if how == "import" {
        // TypeScript sources are often imported with the extension of the compiled file.
        let bare = full.strip_suffix(".js").unwrap_or(&full).to_string();
        for e in ["ts", "tsx", "js", "jsx", "mjs", "vue", "svelte", "css", "scss", "json"] {
            tries.push(format!("{bare}.{e}"));
            tries.push(format!("{bare}/index.{e}"));
        }
        if let Some(m) = full.strip_suffix(".rs") {
            tries.push(format!("{m}/mod.rs"));
            // `mod b;` inside a.rs lives in a/b.rs.
            let owner = src.path.strip_suffix(".rs").unwrap_or(&src.path).replace('\\', "/");
            tries.push(format!("{owner}/{base}"));
        }
        if let Some(m) = full.strip_suffix(".py") {
            tries.push(format!("{m}/__init__.py"));
        }
    }
    let mut st =
        c.prepare_cached("SELECT id, name FROM objects WHERE path = ?1 AND kind = 'file' AND deleted_at IS NULL")?;
    for t in tries {
        let t = t.replace('/', std::path::MAIN_SEPARATOR_STR);
        if let Some(hit) = st.query_row([t], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).optional()? {
            return Ok((hit.0 != src.id).then_some(hit));
        }
    }
    if how == "import" {
        return Ok(None);
    }
    let hits: Vec<(i64, String)> = c
        .prepare_cached("SELECT id, name FROM objects WHERE name = ?1 COLLATE NOCASE AND +kind = 'file' AND +deleted_at IS NULL AND id <> ?2 LIMIT 40")?
        .query_map(params![base, src.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if hits.len() == 1 {
        return Ok(hits.into_iter().next());
    }
    // Several files share this name: only accept the one in the same repository or project.
    let Some(home) = container(c, src.id)? else { return Ok(None) };
    let mut near = Vec::new();
    for h in hits {
        if container(c, h.0)? == Some(home) {
            near.push(h);
        }
    }
    Ok(if near.len() == 1 { near.pop() } else { None })
}

fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let p = p.replace('\\', "/");
    for part in p.split('/') {
        match part {
            "." => {}
            "" if !out.is_empty() => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out.join("/")
}

/// Exact copies point to the first one indexed, so a large group is a star and not a mesh.
fn duplicates(c: &Connection, o: &Obj, w: &Weights, f: &mut Found) -> Result<()> {
    let Some(hash) = o.hash.as_ref().filter(|_| o.size > 0) else { return Ok(()) };
    let ids: Vec<(i64, String)> = c
        .prepare_cached("SELECT id, name FROM objects WHERE hash = ?1 AND +kind = 'file' AND +deleted_at IS NULL ORDER BY +id LIMIT 200")?
        .query_map([hash], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let Some((first, _)) = ids.first() else { return Ok(()) };
    for (id, _) in &ids[1..] {
        if *first == o.id || *id == o.id {
            add(f, *id, *first, "duplicate_of", "hash", "Identical contents (same BLAKE3 hash)".into(), w.duplicate);
        }
    }
    Ok(())
}

fn versions(c: &Connection, o: &Obj, w: &Weights, f: &mut Found) -> Result<()> {
    let (base, marked) = analyze::version_base(&o.name);
    let near = "SELECT id, name, hash, created_at FROM objects
                WHERE parent = ?1 AND +ext = ?2 AND +kind = 'file' AND +deleted_at IS NULL AND id <> ?3 AND name LIKE ?4 ESCAPE '\\' LIMIT 50";
    let like = format!("{}%", base.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let rows: Vec<(i64, String, Option<String>, Option<i64>)> = c
        .prepare_cached(near)?
        .query_map(params![o.parent, o.ext, o.id, like], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, name, hash, created) in rows {
        let (b, m) = analyze::version_base(&name);
        if b != base || !(m || marked) || (hash.is_some() && hash == o.hash) {
            continue;
        }
        // The one without a marker is the original; between two versions, the older one is.
        let this_is_newer = match (marked, m) {
            (true, false) => true,
            (false, true) => false,
            _ => (o.created, o.id) > (created, id),
        };
        let (s, t, other) = if this_is_newer { (o.id, id, &name) } else { (id, o.id, &o.name) };
        add(f, s, t, "derived_from", "version", format!("Named like a version of {other}"), w.version);
    }
    Ok(())
}

/// TF-IDF comparison. Candidates come from the inverted index, never from all pairs.
fn similar(c: &Connection, o: &Obj, w: &Weights, corpus: &mut Corpus, f: &mut Found) -> Result<()> {
    // A term present in a large share of files says nothing about any two of them.
    let common = (corpus.files / 10).clamp(8, 400);
    let own = weighted(c, o.id, corpus)?;
    let mut shared: HashMap<i64, f64> = HashMap::new();
    let mut used = 0;
    let mut post =
        c.prepare_cached("SELECT object_id FROM object_terms WHERE term = ?1 AND object_id <> ?2 LIMIT 401")?;
    for (term, weight, df) in &own {
        let quota = !term.contains(':');
        if *df < 2 || *df > common || (quota && used >= QUERY_TERMS) {
            continue;
        }
        used += usize::from(quota);
        for id in post.query_map(params![term, o.id], |r| r.get::<_, i64>(0))? {
            *shared.entry(id?).or_default() += weight;
        }
    }
    // Rank cheaply by shared weight, then compare only the best candidates in full.
    let mut ranked: Vec<_> = shared.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut alive = c.prepare_cached("SELECT EXISTS(SELECT 1 FROM objects WHERE id = ?1 AND deleted_at IS NULL)")?;
    let mut best = Vec::new();
    for (id, _) in ranked {
        if best.len() == MAX_SIMILAR * 4 {
            break;
        }
        if alive.query_row([id], |r| r.get(0))? {
            best.push(id);
        }
    }
    // Pairs found from the other side stay in the comparison, or the two sides would undo each other.
    let known: Vec<i64> = c
        .prepare_cached(
            "SELECT CASE WHEN source_id = ?1 THEN target_id ELSE source_id END FROM relationships
             WHERE (source_id = ?1 OR target_id = ?1) AND +type = 'similar_to' AND origin = 'inferred'",
        )?
        .query_map([o.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &known {
        if !best.contains(id) {
            best.push(*id);
        }
    }

    let mine: HashMap<&str, f64> = own.iter().filter(|t| !t.0.contains(':')).map(|t| (t.0.as_str(), t.1)).collect();
    let norm = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>().sqrt();
    let my_norm = norm(&mut mine.values().copied());
    let my_name: Vec<&str> = own.iter().filter_map(|t| t.0.strip_prefix(analyze::NAME)).collect();
    let copies: Vec<i64> = c
        .prepare_cached("SELECT id FROM objects WHERE hash = ?1 AND size > 0 AND deleted_at IS NULL LIMIT 200")?
        .query_map([&o.hash], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut kept = 0;
    for id in best {
        // An exact copy is a stronger statement than being similar.
        if copies.contains(&id) {
            continue;
        }
        if kept >= MAX_SIMILAR && !known.contains(&id) {
            continue;
        }
        let (a, b) = (o.id.min(id), o.id.max(id));
        let other = corpus.terms(c, id)?;
        let mut hit = false;

        let mut dot = 0.0;
        let mut top: Vec<(&str, f64)> = Vec::new();
        for (t, x, df) in other.iter().filter(|t| !t.0.contains(':')) {
            if let Some(y) = mine.get(t.as_str()) {
                dot += x * y;
                if *df <= common {
                    top.push((t, x * y));
                }
            }
        }
        let cosine = dot / (my_norm * norm(&mut other.iter().filter(|t| !t.0.contains(':')).map(|t| t.1))).max(1e-9);
        if top.len() >= MIN_SHARED && cosine >= MIN_COSINE {
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let words: Vec<&str> = top.iter().take(4).map(|t| t.0).collect();
            let strength = (0.55 + 0.45 * ((cosine - MIN_COSINE) / 0.5).min(1.0)) * w.content;
            add(f, a, b, "similar_to", "content", format!("Share the terms {}", words.join(", ")), strength);
            hit = true;
        }

        let entities: Vec<&str> = other
            .iter()
            .filter(|t| {
                t.0.contains(':') && !t.0.starts_with(analyze::NAME) && t.2 <= common && own.iter().any(|m| m.0 == t.0)
            })
            .filter_map(|t| t.0.split_once(':').map(|x| x.1))
            .take(3)
            .collect();
        if !entities.is_empty() {
            add(f, a, b, "similar_to", "entity", format!("Both contain {}", entities.join(", ")), w.entity);
            hit = true;
        }

        let theirs: Vec<&str> = other.iter().filter_map(|t| t.0.strip_prefix(analyze::NAME)).collect();
        let both: Vec<&str> = my_name.iter().filter(|t| theirs.contains(t)).copied().collect();
        let union = my_name.len() + theirs.len() - both.len();
        if both.len() >= 2 && both.len() as f64 / union as f64 >= 0.5 {
            add(f, a, b, "similar_to", "title", format!("Names share {}", both.join(", ")), w.title);
            hit = true;
        }
        kept += usize::from(hit);
    }
    Ok(())
}

/// Terms of an object with TF-IDF weight and document frequency, strongest first.
fn weighted(c: &Connection, id: i64, corpus: &mut Corpus) -> Result<Vec<Term>> {
    let mut st = c.prepare_cached("SELECT term, count FROM object_terms WHERE object_id = ?1")?;
    let mut rows = st.query([id])?;
    let mut v = Vec::new();
    while let Some(r) = rows.next()? {
        let (term, count): (String, i64) = (r.get(0)?, r.get(1)?);
        let df = corpus.of(c, &term)?;
        let idf = ((corpus.files as f64 + 1.0) / df.max(1) as f64).ln().max(0.01);
        v.push((term, (1.0 + (count as f64).ln()) * idf, df));
    }
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(v)
}

/// The terms that best tell an object apart from the rest.
pub fn keywords(c: &Connection, id: i64, limit: usize) -> Result<Vec<(String, i64)>> {
    let mut st = c.prepare_cached("SELECT count FROM object_terms WHERE object_id = ?1 AND term = ?2")?;
    weighted(c, id, &mut Corpus::load(c)?)?
        .into_iter()
        .filter(|t| !t.0.contains(':'))
        .take(limit)
        .map(|(t, ..)| {
            let k = st.query_row(params![id, t], |r| r.get(0))?;
            Ok((t, k))
        })
        .collect()
}

fn near_in_time(c: &Connection, o: &Obj, w: &Weights, f: &mut Found) -> Result<()> {
    let Some(mine) = o.modified else { return Ok(()) };
    let mut st = c.prepare_cached("SELECT modified_at FROM objects WHERE id = ?1")?;
    for ((s, t, kind), ev) in f.iter_mut() {
        if !matches!(*kind, "similar_to" | "references") {
            continue;
        }
        let other: Option<i64> = st.query_row([if *s == o.id { *t } else { *s }], |r| r.get(0))?;
        if other.is_some_and(|m| (m - mine).abs() <= NEAR_MS) && w.temporal > 0.0 {
            ev.push(Evidence {
                strategy: "temporal",
                detail: "Modified within ten minutes of each other".into(),
                weight: w.temporal,
            });
        }
    }
    Ok(())
}

fn store(c: &Connection, id: i64, found: Found) -> Result<()> {
    // Containers keep the links of their contents, which are worked out from the other side.
    let old: Vec<(i64, i64, i64, String)> = c
        .prepare_cached(
            "SELECT r.id, r.source_id, r.target_id, r.type FROM relationships r
             WHERE r.origin = 'inferred' AND (r.source_id = ?1 OR (r.target_id = ?1 AND r.type <> 'belongs_to'))
               AND NOT EXISTS (SELECT 1 FROM relationship_decisions d
                               WHERE d.source_id = r.source_id AND d.target_id = r.target_id AND d.type = r.type AND d.decision = 'accepted')",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rid, s, t, kind) in old {
        if !found.keys().any(|k| k.0 == s && k.1 == t && k.2 == kind) {
            c.prepare_cached("DELETE FROM relationships WHERE id = ?1")?.execute([rid])?;
        }
    }
    let mut keys: Vec<_> = found.into_iter().collect();
    keys.sort_by_key(|(k, _)| *k);
    for ((s, t, kind), ev) in keys {
        let blocked: bool = c
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM relationship_decisions WHERE source_id = ?1 AND target_id = ?2 AND type = ?3 AND decision = 'rejected')
                     OR EXISTS(SELECT 1 FROM relationships WHERE source_id = ?1 AND target_id = ?2 AND type = ?3 AND origin = 'user')",
            )?
            .query_row(params![s, t, kind], |r| r.get(0))?;
        if blocked {
            continue;
        }
        let confidence = combine(ev.iter().map(|e| e.weight));
        let method = ev.iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).map_or("", |e| e.strategy);
        let rid: i64 = c
            .prepare_cached(
                "INSERT INTO relationships(source_id, target_id, type, confidence, method, origin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'inferred', ?6)
                 ON CONFLICT(source_id, target_id, type) DO UPDATE SET confidence = excluded.confidence, method = excluded.method
                 RETURNING id",
            )?
            .query_row(params![s, t, kind, confidence, method, now_ms()], |r| r.get(0))?;
        // Each pair is worked out from both sides, usually with the same result.
        let same = {
            let mut st = c.prepare_cached(
                "SELECT strategy, detail, weight FROM relationship_evidence WHERE relationship_id = ?1 ORDER BY id",
            )?;
            let mut rows = st.query([rid])?;
            let mut left = ev.iter();
            let mut same = true;
            while let Some(r) = rows.next()? {
                let (strategy, detail, weight): (String, String, f64) = (r.get(0)?, r.get(1)?, r.get(2)?);
                same &= left
                    .next()
                    .is_some_and(|e| e.strategy == strategy && e.detail == detail && (e.weight - weight).abs() < 1e-9);
            }
            same && left.next().is_none()
        };
        if same {
            continue;
        }
        c.prepare_cached("DELETE FROM relationship_evidence WHERE relationship_id = ?1")?.execute([rid])?;
        for e in ev {
            c.prepare_cached(
                "INSERT INTO relationship_evidence(relationship_id, strategy, detail, weight) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![rid, e.strategy, e.detail, e.weight])?;
        }
    }
    Ok(())
}

// ---- what the user decides ----

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Accepted,
    Rejected,
}

fn key(c: &Connection, id: i64) -> Result<(i64, i64, String, String)> {
    c.query_row("SELECT source_id, target_id, type, origin FROM relationships WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })
    .optional()?
    .ok_or_else(|| Error::Invalid("That connection no longer exists".into()))
}

/// Confirms an inferred connection, or removes any connection for good.
pub fn decide(c: &Connection, id: i64, d: Decision) -> Result<()> {
    let (s, t, kind, origin) = key(c, id)?;
    if origin == "inferred" {
        let word = if d == Decision::Accepted { "accepted" } else { "rejected" };
        c.execute(
            "INSERT INTO relationship_decisions(source_id, target_id, type, decision, decided_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT DO UPDATE SET decision = excluded.decision, decided_at = excluded.decided_at",
            params![s, t, kind, word, now_ms()],
        )?;
    }
    if d == Decision::Rejected {
        c.execute("DELETE FROM relationships WHERE id = ?1", [id])?;
    }
    Ok(())
}

pub fn connect(c: &Connection, source: i64, target: i64, kind: &str) -> Result<i64> {
    if source == target {
        return Err(Error::Invalid("An object cannot be connected to itself".into()));
    }
    if !TYPES.contains(&kind) {
        return Err(Error::Invalid(format!("Unknown connection type: {kind}")));
    }
    for id in [source, target] {
        crate::query::get(c, id)?;
    }
    c.execute(
        "DELETE FROM relationship_decisions WHERE source_id = ?1 AND target_id = ?2 AND type = ?3",
        params![source, target, kind],
    )?;
    c.execute(
        "DELETE FROM relationships WHERE source_id = ?1 AND target_id = ?2 AND type = ?3",
        params![source, target, kind],
    )?;
    c.execute(
        "INSERT INTO relationships(source_id, target_id, type, confidence, method, origin, created_at) VALUES (?1, ?2, ?3, 1, 'user', 'user', ?4)",
        params![source, target, kind, now_ms()],
    )?;
    let id = c.last_insert_rowid();
    c.execute(
        "INSERT INTO relationship_evidence(relationship_id, strategy, detail, weight) VALUES (?1, 'user', 'Connected by you', 1)",
        [id],
    )?;
    Ok(id)
}

/// Replaces a connection with one of another type, remembering that the old type was wrong.
pub fn change_type(c: &Connection, id: i64, kind: &str) -> Result<i64> {
    let (s, t, old, _) = key(c, id)?;
    if old == kind {
        return Ok(id);
    }
    let new = connect(c, s, t, kind)?;
    decide(c, id, Decision::Rejected)?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_accumulates_without_exceeding_certainty() {
        assert_eq!(combine([].into_iter()), 0.0);
        assert!((combine([0.5, 0.5].into_iter()) - 0.75).abs() < 1e-9);
        assert_eq!(combine([1.0, 0.2].into_iter()), 1.0);
    }

    #[test]
    fn paths_normalize() {
        assert_eq!(normalize(r"C:\a\b/../c/./d.ts"), "C:/a/c/d.ts");
    }
}
