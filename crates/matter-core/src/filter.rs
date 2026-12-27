//! One filter language for the search box and for smart collections.
//!
//! A query such as `type:pdf modified:last-30-days postgres` becomes a list of
//! [`Rule`]s, and rules compile to SQL conditions over the alias `o`.

use crate::{Error, Result};
use chrono::{Datelike, Days, Local, Months, NaiveDate, TimeZone};
use rusqlite::types::Value;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub field: String,
    pub operator: String,
    pub value: String,
}

impl Rule {
    pub fn new(field: &str, operator: &str, value: &str) -> Self {
        Self { field: field.into(), operator: operator.into(), value: value.into() }
    }
}

const FIELDS: &[(&str, &str)] = &[
    ("name", "name"),
    ("content", "content"),
    ("text", "content"),
    ("type", "type"),
    ("ext", "type"),
    ("category", "category"),
    ("is", "category"),
    ("kind", "kind"),
    ("size", "size"),
    ("created", "created"),
    ("modified", "modified"),
    ("tag", "tag"),
    ("space", "space"),
    ("collection", "collection"),
    ("in", "path"),
    ("path", "path"),
    ("repo", "container"),
    ("project", "container"),
    ("related", "related"),
    ("hash", "hash"),
    ("status", "status"),
];

/// Splits on spaces, keeping quoted parts whole.
fn tokens(q: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let (mut cur, mut quoted, mut had_quote) = (String::new(), false, false);
    for c in q.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                had_quote = true;
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), had_quote));
                }
                had_quote = false;
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push((cur, had_quote));
    }
    out
}

/// Never fails: anything that is not a known `field:value` is searched as text.
pub fn parse(q: &str) -> Vec<Rule> {
    tokens(q)
        .into_iter()
        .filter_map(|(t, _)| {
            let (neg, body) = match t.strip_prefix('-') {
                Some(b) if !b.is_empty() => (true, b),
                _ => (false, t.as_str()),
            };
            if let Some((k, v)) = body.split_once(':') {
                if let Some((_, field)) = FIELDS.iter().find(|(n, _)| *n == k.to_lowercase()) {
                    if v.is_empty() {
                        // Still being typed.
                        return None;
                    }
                    let (op, v) = match (v.strip_prefix('>'), v.strip_prefix('<')) {
                        (Some(v), _) => ("gt", v),
                        (_, Some(v)) => ("lt", v),
                        _ => ("is", v),
                    };
                    let op = if neg { "not" } else { op };
                    return Some(Rule::new(field, op, v));
                }
            }
            Some(Rule::new("any", if neg { "not" } else { "contains" }, body))
        })
        .collect()
}

/// Words to highlight in results.
pub fn words(rules: &[Rule]) -> Vec<String> {
    rules
        .iter()
        .filter(|r| r.operator != "not" && matches!(r.field.as_str(), "any" | "name" | "content"))
        .flat_map(|r| r.value.split_whitespace().map(str::to_string))
        .collect()
}

fn like(v: &str) -> String {
    format!("%{}%", v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

fn quote(v: &str) -> String {
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// Full-text phrase whose last word may be incomplete, or `None` without any letter or digit.
pub fn phrase(v: &str) -> Option<String> {
    // A single Latin letter would match nearly every file.
    let letters = v.chars().filter(|c| c.is_alphanumeric()).map(|c| 1 + usize::from(!c.is_ascii())).sum::<usize>();
    (letters >= 2).then(|| format!("{}*", quote(v)))
}

struct Sql {
    text: String,
    args: Vec<Value>,
}

fn sql(text: &str, args: impl IntoIterator<Item = Value>) -> Sql {
    Sql { text: text.into(), args: args.into_iter().collect() }
}

fn name(v: &str) -> Sql {
    // The trigram index needs three characters or more.
    if v.chars().count() >= 3 {
        sql("o.id IN (SELECT rowid FROM names_fts WHERE names_fts MATCH ?)", [quote(v).into()])
    } else {
        sql("o.name LIKE ? ESCAPE '\\'", [like(v).into()])
    }
}

fn content(v: &str) -> Sql {
    match phrase(v) {
        Some(p) => sql("o.id IN (SELECT rowid FROM content_fts WHERE content_fts MATCH ?)", [p.into()]),
        None => sql("0", []),
    }
}

/// `5mb`, `1.5 GB` or plain bytes.
pub fn parse_size(v: &str) -> Result<i64> {
    let v = v.trim().to_lowercase();
    let split = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    let n: f64 = v[..split].parse().map_err(|_| Error::Invalid(format!("\"{v}\" is not a size. Try 5mb.")))?;
    let unit = match v[split..].trim() {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024f64.powi(2),
        "g" | "gb" => 1024f64.powi(3),
        "t" | "tb" => 1024f64.powi(4),
        u => return Err(Error::Invalid(format!("\"{u}\" is not a unit of size. Use kb, mb or gb."))),
    };
    Ok((n * unit) as i64)
}

pub fn day_start(d: NaiveDate) -> i64 {
    let t = d.and_hms_opt(0, 0, 0).expect("midnight is a valid time");
    // Where clocks skip midnight, the day starts at the first hour that exists.
    Local
        .from_local_datetime(&t)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(t + chrono::Duration::hours(1))).earliest())
        .map_or_else(|| t.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

/// Half-open range of milliseconds for `today`, `last-30-days`, `this-month`, `2026`, `2026-12` or `2026-12-27`.
pub fn parse_date(v: &str, today: NaiveDate) -> Result<(i64, i64)> {
    let bad = || Error::Invalid(format!("\"{v}\" is not a date. Try today, last-7-days, 2026-12 or 2026-12-31."));
    let s = v.trim().to_lowercase().replace([' ', '_'], "-");
    let next = |d: NaiveDate| d.succ_opt().unwrap_or(d);
    let (a, b) = match s.as_str() {
        "today" => (today, next(today)),
        "yesterday" => (today - Days::new(1), today),
        "this-week" => {
            let a = today - Days::new(today.weekday().num_days_from_monday().into());
            (a, a + Days::new(7))
        }
        "this-month" => {
            let a = today.with_day(1).ok_or_else(bad)?;
            (a, a + Months::new(1))
        }
        "this-year" => {
            let a = NaiveDate::from_ymd_opt(today.year(), 1, 1).ok_or_else(bad)?;
            (a, a + Months::new(12))
        }
        _ => {
            if let Some(n) =
                s.strip_prefix("last-").and_then(|r| r.strip_suffix("-days").or_else(|| r.strip_suffix("-day")))
            {
                let n: u64 = n.parse().ok().filter(|n| (1..=36_500).contains(n)).ok_or_else(bad)?;
                (today - Days::new(n - 1), next(today))
            } else {
                let p: Vec<&str> = s.split('-').collect();
                let num = |i: usize| p.get(i).and_then(|x| x.parse::<u32>().ok()).ok_or_else(bad);
                let year = p[0]
                    .parse::<i32>()
                    .ok()
                    .filter(|y| (1600..=9998).contains(y) && p[0].len() == 4)
                    .ok_or_else(bad)?;
                match p.len() {
                    1 => {
                        let a = NaiveDate::from_ymd_opt(year, 1, 1).ok_or_else(bad)?;
                        (a, a + Months::new(12))
                    }
                    2 => {
                        let a = NaiveDate::from_ymd_opt(year, num(1)?, 1).ok_or_else(bad)?;
                        (a, a + Months::new(1))
                    }
                    3 => {
                        let a = NaiveDate::from_ymd_opt(year, num(1)?, num(2)?).ok_or_else(bad)?;
                        (a, next(a))
                    }
                    _ => return Err(bad()),
                }
            }
        }
    };
    Ok((day_start(a), day_start(b)))
}

fn compile_one(r: &Rule) -> Result<Sql> {
    let v = r.value.trim();
    let op = r.operator.as_str();
    if v.is_empty() {
        return Err(Error::Invalid(format!("The rule on {} needs a value", r.field)));
    }
    Ok(match r.field.as_str() {
        "any" => {
            let (n, c) = (name(v), content(v));
            let mut s = sql(&format!("({} OR {} OR o.id IN (SELECT ot.object_id FROM object_tags ot JOIN tags t ON t.id = ot.tag_id WHERE t.name LIKE ? ESCAPE '\\'))", n.text, c.text), n.args);
            s.args.extend(c.args);
            s.args.push(like(v).into());
            s
        }
        "name" => name(v),
        "content" => content(v),
        "type" => {
            let exts: Vec<Value> = v.split(',').map(|e| e.trim().trim_start_matches('.').to_lowercase().into()).collect();
            sql(&format!("o.ext IN ({})", vec!["?"; exts.len()].join(",")), exts)
        }
        "category" => sql("o.category = ?", [v.to_lowercase().into()]),
        "kind" => sql("o.kind = ?", [v.to_lowercase().into()]),
        "status" => sql("o.extraction_status = ?", [v.to_lowercase().into()]),
        "hash" => sql("o.hash LIKE ? || '%'", [v.to_lowercase().into()]),
        "path" => sql("o.path LIKE ? ESCAPE '\\'", [like(v).into()]),
        "size" => {
            let n = parse_size(v)?;
            sql(match op { "gt" => "o.size > ?", "lt" => "o.size < ?", _ => "o.size = ?" }, [n.into()])
        }
        f @ ("created" | "modified") => {
            let (a, b) = parse_date(v, Local::now().date_naive())?;
            let col = format!("o.{f}_at");
            match op {
                "gt" => sql(&format!("{col} >= ?"), [b.into()]),
                "lt" => sql(&format!("{col} < ?"), [a.into()]),
                _ => sql(&format!("({col} >= ? AND {col} < ?)"), [a.into(), b.into()]),
            }
        }
        "tag" => sql("o.id IN (SELECT ot.object_id FROM object_tags ot JOIN tags t ON t.id = ot.tag_id WHERE t.name = ?)", [v.to_string().into()]),
        "space" => sql("o.id IN (SELECT so.object_id FROM space_objects so JOIN spaces s ON s.id = so.space_id WHERE s.name = ? COLLATE NOCASE)", [v.to_string().into()]),
        "collection" => sql("o.id IN (SELECT co.object_id FROM collection_objects co JOIN collections k ON k.id = co.collection_id WHERE k.name = ? COLLATE NOCASE)", [v.to_string().into()]),
        "container" => sql(
            "o.id IN (SELECT r.source_id FROM relationships r JOIN objects p ON p.id = r.target_id
                      WHERE r.type = 'belongs_to' AND p.kind IN ('repository','project') AND (? = '*' OR p.name = ? COLLATE NOCASE))",
            [v.to_string().into(), v.to_string().into()],
        ),
        "related" => sql(
            "o.id IN (SELECT CASE WHEN p.id = r.source_id THEN r.target_id ELSE r.source_id END FROM relationships r
                      JOIN objects p ON p.id IN (r.source_id, r.target_id) WHERE p.name = ? COLLATE NOCASE)",
            [v.to_string().into()],
        ),
        f => return Err(Error::Invalid(format!("Unknown field: {f}"))),
    })
}

/// SQL condition and its arguments. No rules means everything matches.
pub fn compile(rules: &[Rule], all: bool) -> Result<(String, Vec<Value>)> {
    let mut parts = Vec::new();
    let mut args = Vec::new();
    for r in rules {
        let s = compile_one(r)?;
        parts.push(if r.operator == "not" { format!("NOT coalesce({}, 0)", s.text) } else { s.text });
        args.extend(s.args);
    }
    let text =
        if parts.is_empty() { "1".into() } else { format!("({})", parts.join(if all { " AND " } else { " OR " })) };
    Ok((text, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_documented_example() {
        let r = parse(r#"type:pdf modified:last-30-days content:postgresql -draft "two words" size:>5mb http://x"#);
        assert_eq!(
            r,
            [
                Rule::new("type", "is", "pdf"),
                Rule::new("modified", "is", "last-30-days"),
                Rule::new("content", "is", "postgresql"),
                Rule::new("any", "not", "draft"),
                Rule::new("any", "contains", "two words"),
                Rule::new("size", "gt", "5mb"),
                Rule::new("any", "contains", "http://x"),
            ]
        );
        assert!(parse("tag:").is_empty());
    }

    #[test]
    fn sizes_and_dates() {
        assert_eq!(parse_size("1.5 MB").unwrap(), 1_572_864);
        assert!(parse_size("big").is_err() && parse_size("5 parsecs").is_err());
        let d = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let days = |s: &str| parse_date(s, d).map(|(a, b)| ((b - a) as f64 / 86_400_000.0).round() as i64).unwrap();
        assert_eq!(
            (days("today"), days("last-7-days"), days("2026-02"), days("2026"), days("this-week")),
            (1, 7, 28, 365, 7)
        );
        for bad in ["2026-13", "soon", "last-0-days", "2026-02-30", "1"] {
            assert!(parse_date(bad, d).is_err(), "{bad}");
        }
    }
}
