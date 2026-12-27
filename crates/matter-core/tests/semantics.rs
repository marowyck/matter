//! Extraction, relationships, search and organization over the sample files.

use matter_core::{
    backup,
    collections::{self, CollectionInput},
    filter::Rule,
    graph::{self, GraphQuery},
    query::{self, Detail, Link, ListQuery},
    relate::{self, Decision},
    sample,
    settings::Pace,
    spaces::{self, SpaceInput},
    tags,
    timeline::{self, TimelineQuery},
    Engine,
};
use std::{fs, path::PathBuf, time::Duration};

struct Lab {
    _tmp: tempfile::TempDir,
    files: PathBuf,
    db: PathBuf,
}

fn open(db: &std::path::Path) -> Engine {
    let e = Engine::open(db, env!("CARGO_BIN_EXE_matter-extract").into(), |_| {}).unwrap();
    let mut s = e.settings();
    s.pace = Pace::Full;
    e.update_settings(s).unwrap();
    e
}

fn sample_lab() -> (Lab, Engine) {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let files = sample::create(&base).unwrap();
    let lab = Lab { files, db: base.join("m.db"), _tmp: tmp };
    let e = open(&lab.db);
    e.add_root(&lab.files).unwrap();
    assert!(e.wait_idle(Duration::from_secs(40)), "{:?}", e.status());
    (lab, e)
}

fn id(e: &Engine, name: &str) -> i64 {
    e.db()
        .read(|c| {
            Ok(c.query_row("SELECT id FROM objects WHERE name = ?1 AND deleted_at IS NULL", [name], |r| r.get(0))?)
        })
        .expect(name)
}

fn detail(e: &Engine, name: &str) -> Detail {
    let i = id(e, name);
    e.db().read(|c| query::detail(c, i)).unwrap()
}

fn link<'a>(d: &'a Detail, other: &str, kind: &str) -> Option<&'a Link> {
    d.connections.iter().find(|l| l.other.name == other && l.kind == kind)
}

fn search(e: &Engine, text: &str) -> Vec<String> {
    let q = ListQuery { text: text.into(), limit: 100, snippets: true, ..Default::default() };
    let mut v: Vec<String> =
        e.db().read(|c| query::list(c, &q)).unwrap().items.into_iter().map(|i| i.object.name).collect();
    v.sort();
    v
}

#[test]
fn relationships_have_real_evidence() {
    let (_lab, e) = sample_lab();
    let d = detail(&e, "connection-pooling.md");
    let r = link(&d, "database.rs", "references").expect("mentions database.rs");
    assert!(r.outgoing && r.evidence.iter().any(|x| x.strategy == "mention"));
    assert!(link(&d, "2026-12-14-review.md", "references").is_some_and(|l| !l.outgoing), "incoming mention");
    assert_eq!(link(&d, "connection-pooling (1).md", "duplicate_of").unwrap().confidence, 1.0);
    let repo = link(&d, "atlas-api", "belongs_to").unwrap();
    assert_eq!(repo.other.kind, "repository");
    let near = link(&d, "chapter-3-concurrency.md", "similar_to").expect("shares vocabulary");
    assert!(
        near.confidence < 1.0 && near.evidence.iter().any(|x| x.detail.contains("ATLAS-118")),
        "{:?}",
        near.evidence
    );

    let index = detail(&e, "index.ts");
    assert!(link(&index, "client.ts", "references").unwrap().evidence[0].detail.starts_with("Imports"));
    assert!(link(&detail(&e, "main.rs"), "auth.rs", "references").is_some());
    let v1 = detail(&e, "chapter-3-concurrency v1.md");
    assert!(link(&v1, "chapter-3-concurrency.md", "derived_from").unwrap().outgoing);

    // Everything was written within seconds, yet time alone connects nothing.
    let alone: i64 = e
        .db()
        .read(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM relationships r WHERE NOT EXISTS
           (SELECT 1 FROM relationship_evidence x WHERE x.relationship_id = r.id AND x.strategy <> 'temporal')",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(alone, 0);
}

#[test]
fn user_decisions_survive_reindexing() {
    let (lab, e) = sample_lab();
    let d = detail(&e, "connection-pooling.md");
    let bad = link(&d, "database.rs", "references").unwrap().id;
    let good = link(&d, "chapter-3-concurrency.md", "similar_to").unwrap().id;
    let (a, b) = (id(&e, "auth.rs"), id(&e, "invoice-0412.txt"));
    let mine = e
        .db()
        .write(|c| {
            relate::decide(c, bad, Decision::Rejected)?;
            relate::decide(c, good, Decision::Accepted)?;
            assert!(relate::connect(c, a, a, "related_to").is_err());
            assert!(relate::connect(c, a, b, "nonsense").is_err());
            relate::connect(c, a, b, "related_to")
        })
        .unwrap();
    // Unrelated new text removes the evidence that the accepted connection had.
    fs::write(lab.files.join("atlas-api/docs/connection-pooling.md"), "Now it only mentions database.rs").unwrap();
    fs::write(lab.files.join("atlas-api/src/auth.rs"), "// rewritten").unwrap();
    std::thread::sleep(Duration::from_millis(900));
    assert!(e.wait_idle(Duration::from_secs(30)));
    let d = detail(&e, "connection-pooling.md");
    assert!(d.preview.as_ref().unwrap().starts_with("Now it only"));
    assert!(link(&d, "database.rs", "references").is_none(), "rejected stays rejected");
    assert!(link(&d, "chapter-3-concurrency.md", "similar_to").is_some_and(|l| l.accepted));
    assert!(link(&d, "config.toml", "references").is_none(), "stale evidence is dropped");
    assert!(link(&d, "connection-pooling (1).md", "duplicate_of").is_none(), "no longer identical");
    assert!(link(&detail(&e, "auth.rs"), "invoice-0412.txt", "related_to").is_some_and(|l| l.origin == "user"));

    e.db().write(|c| relate::change_type(c, mine, "created_with")).unwrap();
    let d = detail(&e, "auth.rs");
    assert!(
        link(&d, "invoice-0412.txt", "created_with").is_some() && link(&d, "invoice-0412.txt", "related_to").is_none()
    );
}

#[test]
fn search_syntax() {
    let (_lab, e) = sample_lab();
    assert_eq!(search(&e, "type:sql"), ["0004_sessions.sql"]);
    assert_eq!(
        search(&e, "content:pgbouncer type:md"),
        ["chapter-3-concurrency.md", "connection-pooling (1).md", "connection-pooling.md"]
    );
    assert_eq!(search(&e, "pgbouncer -name:pooling"), ["chapter-3-concurrency.md"]);
    assert_eq!(search(&e, "modified:last-90-days").len(), 30);
    let recent = search(&e, "modified:last-7-days").len();
    assert!(recent > 0 && recent < 15, "{recent}");
    assert!(search(&e, "modified:2001").is_empty());
    assert!(search(&e, "size:>1mb").is_empty());
    assert_eq!(search(&e, "\"dead tuples\" type:txt"), ["vacuum-cheatsheet.txt"]);
    assert_eq!(search(&e, "related:roadmap.csv"), ["2026-11-26-kickoff.md", "2026-12-14-review.md"]);
    for odd in ["\"", "*", "-", "' OR 1=1 --", "content:\"", "((", "NEAR(", "%", "\\"] {
        search(&e, odd);
    }
    let bad = ListQuery { text: "modified:whenever".into(), limit: 1, ..Default::default() };
    assert!(e.db().read(|c| query::list(c, &bad)).unwrap_err().to_string().contains("not a date"));
    let q = ListQuery { text: "checkpoint".into(), limit: 9, snippets: true, ..Default::default() };
    assert!(e.db().read(|c| query::list(c, &q)).unwrap().items[0]
        .snippet
        .as_ref()
        .unwrap()
        .contains("\u{2}checkpoint\u{3}"));
}

#[test]
fn spaces_collections_tags_and_timeline() {
    let (lab, e) = sample_lab();
    let (a, b) = (id(&e, "outline.md"), id(&e, "chapter-2-storage.md"));
    let input =
        |n: &str| SpaceInput { name: n.into(), description: String::new(), icon: "book".into(), color: "#fff".into() };
    let smart =
        |rules| CollectionInput { name: "k".into(), kind: "smart".into(), space_id: None, match_all: true, rules };
    e.db()
        .write(|c| {
            let s = spaces::save(c, None, &input("University"))?;
            let t = spaces::save(c, None, &input("Writing"))?;
            assert!(spaces::save(c, None, &input("university")).is_err(), "names are unique");
            spaces::add(c, s, &[a, b])?;
            spaces::add(c, t, &[b])?;
            assert_eq!(spaces::related(c, s)?[0].shared, 1);
            spaces::remove(c, s, &[b])?;
            let r = spaces::related(c, s)?;
            assert!(r[0].shared == 0 && r[0].links > 0, "still connected through the outline");
            tags::add(c, a, "#Draft")?;
            tags::add(c, b, "draft")?;
            assert_eq!(tags::list(c)?[0].objects, 2);

            let k = collections::save(
                c,
                None,
                &smart(vec![Rule::new("type", "is", "csv"), Rule::new("content", "is", "hosting")]),
            )?;
            assert_eq!(collections::list(c, None)?[0].objects, 1);
            assert!(collections::add(c, k, &[a]).is_err(), "smart collections fill themselves");
            assert!(collections::save(c, None, &smart(vec![])).is_err());
            assert!(collections::save(c, None, &smart(vec![Rule::new("size", "gt", "huge")])).is_err());
            assert!(collections::suggestions(c)?.iter().all(|s| s.objects > 1));

            let q = TimelineQuery { from: 0, to: i64::MAX, limit: 500, ..Default::default() };
            let kinds: std::collections::HashSet<_> = timeline::buckets(c, &q)?.into_iter().map(|b| b.kind).collect();
            for k in ["created", "modified", "indexed", "connected", "organized"] {
                assert!(kinds.contains(k), "{k}");
            }
            assert!(!timeline::entries(c, &TimelineQuery { object_id: Some(a), ..q })?.is_empty());
            Ok(())
        })
        .unwrap();
    assert_eq!(search(&e, "tag:DRAFT").len(), 2);
    assert_eq!(search(&e, "space:university"), ["outline.md"]);
    assert!(lab.files.join("Thesis/outline.md").exists());
}

#[test]
fn graph_is_bounded_and_connected() {
    let (_lab, e) = sample_lab();
    e.db()
        .read(|c| {
            let g = graph::overview(c, &GraphQuery { limit: 12, ..Default::default() })?;
            assert!(g.total > 25 && g.nodes.iter().filter(|n| n.kind == "file").count() == 12);
            let ids: std::collections::HashSet<_> = g.nodes.iter().map(|n| n.id).collect();
            assert!(!g.edges.is_empty() && g.edges.iter().all(|x| ids.contains(&x.source) && ids.contains(&x.target)));
            assert!(g.nodes.iter().filter(|n| n.kind == "file").all(|n| n.container.is_some_and(|b| ids.contains(&b))));
            let n = graph::neighbours(c, g.nodes[0].id, 5)?;
            assert!(n.nodes.len() > 1);
            assert!(graph::neighbours(c, 999_999, 5).is_err());
            let o = query::overview(c)?;
            assert!(o.files > 25 && o.duplicate_bytes > 0 && !o.containers.is_empty());
            Ok(())
        })
        .unwrap();
}

#[test]
fn damaged_files_are_reported_and_do_not_stop_indexing() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let f = base.join("files");
    fs::create_dir(&f).unwrap();
    fs::write(f.join("broken.pdf"), b"%PDF-1.7\n1 0 obj <</Type /Cat").unwrap();
    fs::write(f.join("broken.docx"), b"PK\x03\x04 nope").unwrap();
    fs::write(
        f.join("noise.pdf"),
        (0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect::<Vec<_>>(),
    )
    .unwrap();
    fs::write(f.join("good.txt"), "still readable").unwrap();
    let e = open(&base.join("m.db"));
    e.add_root(&f).unwrap();
    assert!(e.wait_idle(Duration::from_secs(60)));
    let bad = e.db().read(query::failures).unwrap();
    assert_eq!(bad.len(), 3, "{bad:?}");
    assert_eq!(search(&e, "content:readable"), ["good.txt"]);
    assert!(detail(&e, "broken.pdf").object.hash.is_some(), "metadata survives");
    fs::write(f.join("broken.docx"), b"").unwrap();
    fs::remove_file(f.join("broken.docx")).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(e.db().read(query::failures).unwrap().len(), 2, "errors leave with their file");
}

#[test]
fn backup_restore_and_recovery() {
    let (lab, e) = sample_lab();
    let a = id(&e, "outline.md");
    e.db().write(|c| tags::add(c, a, "kept")).unwrap();
    let b = backup::create(&lab.db).unwrap();
    e.db().write(|c| tags::add(c, a, "later")).unwrap();
    drop(e);
    assert!(backup::restore(&lab.db, "../m.db").is_err());
    backup::restore(&lab.db, &b.name).unwrap();
    let tags_now = |p| {
        let e = open(p);
        let v = e.db().read(tags::list).unwrap();
        v.into_iter().map(|t| t.name).collect::<Vec<_>>()
    };
    assert_eq!(tags_now(&lab.db), ["kept"]);
    assert_eq!(backup::recover(&lab.db).unwrap(), None);

    fs::write(&lab.db, vec![7u8; 8192]).unwrap();
    for s in ["-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{s}", lab.db.display()));
    }
    assert!(backup::recover(&lab.db).unwrap().unwrap().contains("restored the latest backup"));
    assert_eq!(tags_now(&lab.db), ["kept"]);

    // Damage in the middle of the file goes unnoticed at start. The daily check finds it,
    // does not copy it over the good backups, and the next start repairs it.
    let backups = lab.db.with_file_name("m-backups");
    let old = backups.join("matter-1000.db");
    fs::rename(backups.join(&b.name), &old).unwrap();
    let mut bytes = fs::read(&lab.db).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle..middle + 40_000].fill(7);
    fs::write(&lab.db, bytes).unwrap();
    assert!(!backup::daily(&lab.db).unwrap());
    assert_eq!(backup::list(&lab.db).len(), 1);
    assert!(backup::recover(&lab.db).unwrap().is_some());
    assert_eq!(backup::recover(&lab.db).unwrap(), None);
    assert!(backup::daily(&lab.db).unwrap());
    assert_eq!(backup::list(&lab.db).len(), 2);
}
