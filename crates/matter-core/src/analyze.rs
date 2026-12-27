//! Turns text into comparable facts: terms, entities and references to files.

use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

pub const NAME: &str = "name:";
const MAX_TERMS: usize = 64;
const MAX_REFS: usize = 400;

const STOP: &str = "the and for are but not you all any can had her was one our out has him his how its may new now old see two way who did get let put say she too use that this with have from they will would there their what about which when make like time just know take into year your some could them than then look only come over think also back after work first well even want because these give most been were being more very here each such where while should does between through during before under again both other same own those ain aren
que não uma com para por mais dos das como mas foi ele ela seu sua são nos nas pelo pela até isso entre era depois sem mesmo aos seus quem nas esse eles você essa num nem suas meu minha têm numa pelos elas qual nós lhe deles essas esses este dele tem ser está isto aquilo sobre também quando muito já eu só ao
const let var function return import export default class public private static void null true false undefined async await self impl struct enum match mut pub use mod crate string number boolean type interface extends implements throw catch try else elif def lambda none print console log http https www com org html div span href src px rem";

static STOPWORDS: LazyLock<std::collections::HashSet<&'static str>> =
    LazyLock::new(|| STOP.split_whitespace().collect());
static EMAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b").unwrap());
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bhttps?://([a-z0-9.-]+(?:/[a-z0-9_./~-]*)?)").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z]{2,6}-\d{2,8}\b").unwrap());
static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[\w@.\-/\\]*[\w)\-]\.(?:pdf|txt|mdx?|docx?|xlsx?|pptx?|rtf|csv|jsx?|tsx?|mjs|html?|s?css|jsonl?|ya?ml|toml|py|rs|go|sql|sh|ps1|png|jpe?g|webp|svg|gif|zip|bib)\b").unwrap()
});
static JS_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:\bfrom\s*|\bimport\s*\(?\s*|\brequire\(\s*|@import\s+)["'](\.[^"'\n]+)["']"#).unwrap()
});
static PY_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:from\s+([\w.]+)\s+import|import\s+([\w.]+))").unwrap());
static RUST_MOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;").unwrap());
static C_INCLUDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\s*#include\s+"([^"]+)""#).unwrap());
static MD_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\]\(<?([^)\s>]+)"#).unwrap());

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| (3..=32).contains(&w.chars().count())).map(str::to_lowercase)
}

fn meaningful(w: &str) -> bool {
    !STOPWORDS.contains(w)
        && w.chars().any(char::is_alphabetic)
        && !(w.len() >= 8 && w.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The most frequent meaningful terms, plus entities found by fixed patterns.
pub fn terms(text: &str) -> Vec<(String, i64)> {
    let mut n: HashMap<String, i64> = HashMap::new();
    for w in words(text).filter(|w| meaningful(w)) {
        *n.entry(w).or_default() += 1;
    }
    let mut v: Vec<_> = n.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(MAX_TERMS);
    let mut e: HashMap<String, i64> = HashMap::new();
    for m in EMAIL.find_iter(text).take(200) {
        *e.entry(format!("email:{}", m.as_str().to_lowercase())).or_default() += 1;
    }
    for m in URL.captures_iter(text).take(200) {
        let address = m[1].trim_end_matches(['/', '.']).to_lowercase();
        // Every project runs on this machine, so it connects nothing.
        let host = address.split(['/', ':', '?']).next().unwrap_or_default();
        if !matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "example.com" | "www.w3.org") {
            *e.entry(format!("url:{address}")).or_default() += 1;
        }
    }
    for m in CODE.find_iter(text).take(200) {
        *e.entry(format!("code:{}", m.as_str())).or_default() += 1;
    }
    let mut e: Vec<_> = e.into_iter().collect();
    e.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    e.truncate(24);
    v.extend(e);
    v
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or(name, |(s, _)| s)
}

/// Words of a file name, used to compare titles.
pub fn name_terms(name: &str) -> Vec<String> {
    let mut v: Vec<String> = words(&split_camel(stem(name))).filter(|w| !STOPWORDS.contains(w.as_str())).collect();
    v.sort();
    v.dedup();
    v
}

fn split_camel(s: &str) -> String {
    let mut out = String::new();
    let mut low = false;
    for c in s.chars() {
        if c.is_uppercase() && low {
            out.push(' ');
        }
        low = c.is_lowercase();
        out.push(c);
    }
    out
}

static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:[\s_.-]*(?:\(\d{1,3}\)|\bcopy(?:\s*\d+)?|\bcópia|v\d+(?:\.\d+)*|rev\d+|final|draft|old|backup))+$",
    )
    .unwrap()
});

/// The name without version markers, when it has any: `plan v2 (1).md` gives `plan`.
pub fn version_base(name: &str) -> (String, bool) {
    let s = stem(name).to_lowercase();
    let base = VERSION.replace(&s, "").trim().to_string();
    if base.len() < 3 {
        return (s, false);
    }
    let marked = base != s;
    (base, marked)
}

#[derive(Debug, PartialEq)]
pub struct Ref {
    pub how: &'static str,
    pub raw: String,
    pub base: String,
}

/// References to other files, with the strongest kind kept for each.
pub fn references(text: &str, ext: &str) -> Vec<Ref> {
    let mut out: Vec<Ref> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |how, raw: &str| {
        let raw = raw.split(['#', '?']).next().unwrap_or("").replace('\\', "/").replace("%20", " ");
        let base = raw.rsplit('/').next().unwrap_or("").to_string();
        if !base.is_empty() && base.len() < 200 && out.len() < MAX_REFS && seen.insert(raw.clone()) {
            out.push(Ref { how, raw, base });
        }
    };
    let each = |re: &Regex, f: &mut dyn FnMut(&str)| {
        for c in re.captures_iter(text) {
            if let Some(m) = c.iter().skip(1).flatten().next() {
                f(m.as_str());
            }
        }
    };
    match ext {
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte" | "css" | "scss" | "less" => {
            each(&JS_IMPORT, &mut |m| add("import", m))
        }
        "py" => each(&PY_IMPORT, &mut |m| {
            let dots = m.chars().take_while(|c| *c == '.').count();
            let up = match dots {
                0 | 1 => String::new(),
                n => "../".repeat(n - 1),
            };
            let rest = m.trim_start_matches('.').replace('.', "/");
            if !rest.is_empty() {
                add("import", &format!("./{up}{rest}.py"));
            }
        }),
        "rs" => each(&RUST_MOD, &mut |m| add("import", &format!("./{m}.rs"))),
        "c" | "h" | "cpp" | "hpp" | "cc" => each(&C_INCLUDE, &mut |m| add("import", &format!("./{m}"))),
        "md" | "mdx" | "markdown" => each(&MD_LINK, &mut |m| {
            if !m.contains("://") && !m.starts_with('#') && !m.starts_with("mailto:") {
                add("link", m);
            }
        }),
        _ => {}
    }
    // Addresses on the web are not files on this computer.
    let mut local = URL.replace_all(text, " ").into_owned();
    if matches!(ext, "md" | "mdx" | "markdown") {
        // Link targets were already read as links.
        local = MD_LINK.replace_all(&local, " ").into_owned();
    }
    for m in MENTION.find_iter(&local) {
        add("mention", m.as_str());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_skip_noise() {
        let t = terms("The postgres pool and the Postgres server. INV-0412 a@b.com https://x.org/a deadbeefcafe 12345");
        assert_eq!(t[0], ("postgres".into(), 2));
        let has = |s: &str| t.iter().any(|(x, _)| x == s);
        assert!(has("code:INV-0412") && has("email:a@b.com") && has("url:x.org/a"));
        assert!(!terms("see http://localhost:3000/a").iter().any(|t| t.0.starts_with("url:")));
        assert!(!has("the") && !has("deadbeefcafe") && !has("12345"));
    }

    #[test]
    fn versions() {
        assert_eq!(version_base("Plan v2 (1).md"), ("plan".into(), true));
        assert_eq!(version_base("report-final.docx"), ("report".into(), true));
        assert_eq!(version_base("report.docx"), ("report".into(), false));
        assert_eq!(version_base("v2.md"), ("v2".into(), false));
    }

    #[test]
    fn finds_references() {
        let r = references("import a from './db'\nconst x = require(\"../lib/y\")", "ts");
        assert_eq!(r.iter().map(|r| r.raw.as_str()).collect::<Vec<_>>(), ["./db", "../lib/y"]);
        let r = references("See [notes](notes/a%20b.md#top), budget.xlsx and https://x.com/z.pdf", "md");
        assert_eq!(
            r.iter().map(|r| (r.how, r.base.as_str())).collect::<Vec<_>>(),
            [("link", "a b.md"), ("mention", "budget.xlsx")]
        );
        assert_eq!(references("from ..core.db import x", "py")[0].raw, "./../core/db.py");
        assert_eq!(references("pub(crate) mod scan;\nmod tests {", "rs")[0].raw, "./scan.rs");
    }

    #[test]
    fn names() {
        assert_eq!(name_terms("connectionPool-notes_2026.md"), ["2026", "connection", "notes", "pool"]);
    }
}
