//! End-to-end tests of the engine against real temporary folders.

use matter_core::{
    filter::Rule,
    query::{self, ListQuery, Object},
    roots,
    settings::{Pace, Settings},
    Engine,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::TempDir;

struct Lab {
    _tmp: TempDir,
    files: PathBuf,
    db: PathBuf,
}

const WAIT: Duration = Duration::from_secs(20);

impl Lab {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let files = base.join("files");
        fs::create_dir(&files).unwrap();
        Self { files, db: base.join("data").join("matter.db"), _tmp: tmp }
    }
    fn write(&self, rel: &str, body: &str) -> PathBuf {
        let p = self.files.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        p
    }
    fn open(&self) -> Engine {
        let e = Engine::open(&self.db, env!("CARGO_BIN_EXE_matter-extract").into(), |_| {}).unwrap();
        let mut s = e.settings();
        s.pace = Pace::Full;
        e.update_settings(s).unwrap();
        e
    }
    fn indexed(&self) -> Engine {
        let e = self.open();
        e.add_root(&self.files).unwrap();
        assert!(e.wait_idle(WAIT));
        e
    }
}

fn list(e: &Engine, q: ListQuery) -> Vec<Object> {
    let q = ListQuery { limit: 100, ..q };
    e.db().read(|c| query::list(c, &q)).unwrap().items.into_iter().map(|i| i.object).collect()
}

fn find(e: &Engine, name: &str) -> Vec<Object> {
    list(e, ListQuery { rules: vec![Rule::new("name", "contains", name)], include_folders: true, ..Default::default() })
}

fn one(e: &Engine, text: &str) -> Object {
    let mut v = find(e, text);
    assert_eq!(v.len(), 1, "expected one match for {text}: {v:?}");
    v.remove(0)
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn events(e: &Engine, id: i64) -> Vec<String> {
    e.db()
        .read(|c| {
            let mut st = c.prepare("SELECT kind FROM object_events WHERE object_id = ?1 ORDER BY id")?;
            let v = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(v)
        })
        .unwrap()
}

#[test]
fn indexes_real_files_and_persists() {
    let lab = Lab::new();
    lab.write("notes/Relatório final.md", "olá");
    lab.write("a.txt", "abc");
    {
        let e = lab.indexed();
        let o = one(&e, "relatorio");
        assert_eq!((o.ext.as_str(), o.category.as_str(), o.size), ("md", "document", 4));
        assert_eq!(one(&e, "a.txt").hash.unwrap(), blake3::hash(b"abc").to_hex().to_string());
    }
    let e = lab.open();
    assert!(e.wait_idle(WAIT));
    let o = one(&e, "a.txt");
    assert_eq!(events(&e, o.id), ["indexed"], "a restart must not reprocess unchanged files");
}

#[test]
fn live_changes_are_followed() {
    let lab = Lab::new();
    let a = lab.write("a.txt", "one");
    let e = lab.indexed();
    let before = one(&e, "a.txt");

    fs::write(&a, "one two").unwrap();
    until("modification", || {
        let o = one(&e, "a.txt");
        o.size == 7 && o.hash.is_some() && o.hash != before.hash
    });

    fs::rename(&a, lab.files.join("renamed.txt")).unwrap();
    until("rename", || find(&e, "renamed.txt").len() == 1);
    assert_eq!(one(&e, "renamed.txt").id, before.id, "a rename keeps the identity");
    assert!(find(&e, "a.txt").is_empty());

    lab.write("new/deep/b.txt", "b");
    until("new nested file", || find(&e, "b.txt").len() == 1);

    fs::remove_file(lab.files.join("renamed.txt")).unwrap();
    until("deletion", || find(&e, "renamed.txt").is_empty());
}

#[test]
fn renamed_folder_keeps_every_identity() {
    let lab = Lab::new();
    lab.write("old/sub/deep.txt", "x");
    let e = lab.indexed();
    let id = one(&e, "deep.txt").id;
    fs::rename(lab.files.join("old"), lab.files.join("fresh")).unwrap();
    until("folder rename", || one(&e, "deep.txt").path.contains("fresh"));
    let o = one(&e, "deep.txt");
    assert_eq!(o.id, id);
    assert!(o.parent.ends_with("sub") && Path::new(&o.path).exists());
    assert!(find(&e, "old").is_empty());
}

#[test]
fn offline_changes_are_reconciled() {
    let lab = Lab::new();
    let a = lab.write("in/a.txt", "a");
    let b = lab.write("b.txt", "b");
    let id = {
        let e = lab.indexed();
        one(&e, "a.txt").id
    };
    fs::create_dir(lab.files.join("zz")).unwrap();
    fs::rename(a, lab.files.join("zz/moved.txt")).unwrap();
    fs::remove_file(b).unwrap();
    let e = lab.open();
    assert!(e.wait_idle(WAIT));
    assert_eq!(one(&e, "moved.txt").id, id);
    assert!(find(&e, "b.txt").is_empty());
}

#[test]
fn a_returning_file_keeps_its_identity() {
    let lab = Lab::new();
    let a = lab.write("a.txt", "a");
    let e = lab.indexed();
    let id = one(&e, "a.txt").id;
    fs::remove_file(&a).unwrap();
    until("deletion", || find(&e, "a.txt").is_empty());
    fs::write(&a, "again").unwrap();
    until("return", || find(&e, "a.txt").len() == 1);
    assert_eq!(one(&e, "a.txt").id, id);
}

#[test]
fn exclusions_and_kinds() {
    let lab = Lab::new();
    lab.write("app/package.json", "{}");
    lab.write("app/dist/bundle.js", "x");
    lab.write("app/node_modules/m/index.js", "x");
    lab.write("dist/kept.txt", "an ordinary folder called dist");
    lab.write("repo/.git/HEAD", "ref");
    lab.write("skip.tmp", "x");
    let e = lab.indexed();
    for gone in ["bundle.js", "index.js", "HEAD", "skip.tmp"] {
        assert!(find(&e, gone).is_empty(), "{gone}");
    }
    assert_eq!(find(&e, "kept.txt").len(), 1);
    assert_eq!(one(&e, "app").kind, "project");
    assert_eq!(one(&e, "repo").kind, "repository");

    let mut s: Settings = e.settings();
    s.excluded_exts.push(".JSON".into());
    e.update_settings(s).unwrap();
    until("new exclusion", || find(&e, "package.json").is_empty());
}

#[test]
fn pause_and_resume() {
    let lab = Lab::new();
    lab.write("a.txt", "a");
    let e = lab.open();
    e.set_paused(true).unwrap();
    e.add_root(&lab.files).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(find(&e, "a.txt").is_empty());
    assert_eq!(e.status().unwrap().state, "paused");
    e.set_paused(false).unwrap();
    assert!(e.wait_idle(WAIT));
    assert_eq!(find(&e, "a.txt").len(), 1);
}

#[test]
fn interrupted_work_resumes() {
    let lab = Lab::new();
    for i in 0..400 {
        lab.write(&format!("d{}/f{i}.txt", i % 20), &format!("{i}"));
    }
    {
        let e = lab.open();
        e.add_root(&lab.files).unwrap();
        until("partial progress", || e.status().unwrap().queued > 0);
    }
    let e = lab.open();
    assert!(e.wait_idle(WAIT));
    let (n, unhashed): (i64, i64) = e
        .db()
        .read(|c| {
            Ok(c.query_row("SELECT count(*), sum(hash IS NULL) FROM objects WHERE kind = 'file'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?)
        })
        .unwrap();
    assert_eq!((n, unhashed), (400, 0));
}

#[test]
fn root_rules_and_removal() {
    let lab = Lab::new();
    let f = lab.write("sub/a.txt", "a");
    let e = lab.indexed();
    assert!(e.add_root(&lab.files.join("sub")).is_err(), "inside an indexed folder");
    assert!(e.add_root(lab.files.parent().unwrap()).is_err(), "around an indexed folder");
    assert!(e.add_root(&f).is_err(), "not a folder");
    assert!(e.add_root(Path::new("Z:/nope/nothing")).is_err());
    let root = e.db().read(roots::list).unwrap()[0].id;
    e.remove_root(root).unwrap();
    assert!(find(&e, "a.txt").is_empty());
    assert!(f.exists(), "removing a root never touches files");
}

#[cfg(windows)]
#[test]
fn junction_loops_and_escapes_are_not_followed() {
    let lab = Lab::new();
    lab.write("a.txt", "a");
    let outside = lab.db.parent().unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "s").unwrap();
    for (link, to) in [("loop", &lab.files), ("escape", &outside)] {
        let strip = |p: &Path| p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", &strip(&lab.files.join(link)), &strip(to)])
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "could not create the junction");
    }
    let e = lab.indexed();
    assert_eq!(find(&e, "a.txt").len(), 1);
    assert!(find(&e, "secret").is_empty());
}

#[cfg(windows)]
#[test]
fn locked_file_fails_then_retries() {
    use std::os::windows::fs::OpenOptionsExt;
    let lab = Lab::new();
    let p = lab.write("locked.txt", "x");
    lab.write("fine.txt", "y");
    let guard = fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    let e = lab.open();
    e.add_root(&lab.files).unwrap();
    until("the failure to be recorded", || e.status().unwrap().failed == 1);
    assert!(one(&e, "fine.txt").hash.is_some(), "one bad file must not stop the others");
    assert!(one(&e, "locked.txt").hash.is_none());
    drop(guard);
    e.retry_failures().unwrap();
    until("the retry", || one(&e, "locked.txt").hash.is_some());
    assert_eq!(e.status().unwrap().failed, 0);
}

#[test]
fn search_treats_symbols_as_text() {
    let lab = Lab::new();
    lab.write("100%_real.txt", "x");
    lab.write("other.txt", "x");
    let e = lab.indexed();
    assert_eq!(find(&e, "%_").len(), 1);
    assert!(find(&e, "\" OR *").is_empty());
    assert_eq!(list(&e, ListQuery { text: "real txt".into(), ..Default::default() }).len(), 1);
}
