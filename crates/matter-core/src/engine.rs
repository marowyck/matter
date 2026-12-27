//! The background service: owns the database, the watcher and the worker threads.

use crate::{
    analyze,
    db::Db,
    extract::{self, Extracted, Extractor},
    filetype, fsinfo, now_ms,
    relate::{self, Corpus},
    roots,
    scan::{self, Exclusions},
    settings::{Pace, Settings},
    watch::Watch,
    Error, Result,
};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::Serialize;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(250);
const ROOT_CHECK: Duration = Duration::from_secs(20);
const MAX_ATTEMPTS: i64 = 3;
/// How long vanished objects keep their tags and links in case the file returns.
const KEEP_DELETED_MS: i64 = 30 * 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `idle`, `scanning`, `processing`, `connecting` or `paused`.
    pub state: &'static str,
    pub current: Option<String>,
    /// Files seen by the scan in progress.
    pub scanned: u64,
    pub queued: i64,
    /// Objects whose connections are still to be worked out.
    pub unconnected: i64,
    pub failed: i64,
    pub processed: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum EngineEvent {
    Status(Status),
    /// Indexed information changed and views should refresh.
    Changed,
}

type Sink = Box<dyn Fn(EngineEvent) + Send + Sync>;

struct Shared {
    db: Db,
    watch: Watch,
    sink: Sink,
    settings: RwLock<Settings>,
    /// Serializes directory reconciliation between the scanner and the watcher.
    sync: Mutex<()>,
    wake: (Mutex<()>, Condvar),
    stop: AtomicBool,
    changed: AtomicBool,
    scanning: AtomicBool,
    scanned: AtomicU64,
    processed: AtomicU64,
    current: Mutex<Option<String>>,
    extractor: Mutex<Extractor>,
}

pub struct Engine {
    shared: Arc<Shared>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    /// `worker` is a program that calls [`extract::worker_main`] when given [`extract::WORKER_ARG`].
    pub fn open(db_path: &Path, worker: PathBuf, sink: impl Fn(EngineEvent) + Send + Sync + 'static) -> Result<Self> {
        let db = Db::open(db_path)?;
        db.write(|tx| {
            // Whatever was running when the process ended starts again.
            tx.execute("UPDATE indexing_jobs SET status = 'queued' WHERE status = 'running'", [])?;
            tx.execute("DELETE FROM objects WHERE deleted_at < ?1", [now_ms() - KEEP_DELETED_MS])?;
            Ok(())
        })?;
        let settings = db.read(Settings::load)?;
        let shared = Arc::new(Shared {
            db,
            watch: Watch::new()?,
            sink: Box::new(sink),
            settings: RwLock::new(settings),
            sync: Mutex::default(),
            wake: Default::default(),
            stop: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            scanning: AtomicBool::new(false),
            scanned: AtomicU64::new(0),
            processed: AtomicU64::new(0),
            current: Mutex::default(),
            extractor: Mutex::new(Extractor::new(worker)),
        });
        // Watch first, then scan: a change made in between is seen by at least one of them.
        for (id, path) in shared.db.read(roots::paths)? {
            shared.attach_root(id, &path)?;
        }
        let threads = [
            ("matter-scan", Shared::scan_loop as fn(&Shared)),
            ("matter-content", Shared::content_loop),
            ("matter-watch", Shared::watch_loop),
        ]
        .into_iter()
        .map(|(name, run)| {
            let s = shared.clone();
            std::thread::Builder::new().name(name.into()).spawn(move || run(&s)).expect("the system can start a thread")
        })
        .collect();
        Ok(Self { shared, threads: Mutex::new(threads) })
    }

    pub fn db(&self) -> &Db {
        &self.shared.db
    }

    pub fn status(&self) -> Result<Status> {
        self.shared.status()
    }

    pub fn settings(&self) -> Settings {
        self.shared.settings()
    }

    pub fn add_root(&self, path: &Path) -> Result<i64> {
        let (id, path) = roots::add(&self.shared.db, path)?;
        self.shared.attach_root(id, &path)?;
        self.shared.notify();
        Ok(id)
    }

    /// Forgets a folder and everything indexed from it. Files are not touched.
    pub fn remove_root(&self, id: i64) -> Result<()> {
        let _sync = lock(&self.shared.sync);
        let path: Option<String> = self.shared.db.read(|c| {
            Ok(c.query_row("SELECT path FROM indexing_roots WHERE id = ?1", [id], |r| r.get(0)).optional()?)
        })?;
        if let Some(p) = path {
            self.shared.watch.remove(&p);
        }
        self.shared.db.write(|tx| {
            tx.execute("DELETE FROM indexing_roots WHERE id = ?1", [id])?;
            Ok(())
        })?;
        self.shared.changed.store(true, Relaxed);
        Ok(())
    }

    /// Queues a scan of one folder, or of all of them.
    pub fn rescan(&self, root: Option<i64>) -> Result<()> {
        self.shared.queue_scans(root)?;
        self.shared.notify();
        Ok(())
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        let mut s = self.settings();
        s.paused = paused;
        self.apply_settings(s)
    }

    pub fn update_settings(&self, new: Settings) -> Result<()> {
        let (old, new) = (self.settings(), new.normalized());
        let rescan = old.excluded_dirs != new.excluded_dirs || old.excluded_exts != new.excluded_exts;
        let reweigh = old.weights != new.weights;
        self.apply_settings(new)?;
        if rescan {
            self.rescan(None)?;
        }
        if reweigh {
            self.shared.db.write(|tx| {
                tx.execute("UPDATE objects SET relate_pending = 1", [])?;
                Ok(())
            })?;
            self.shared.notify();
        }
        Ok(())
    }

    fn apply_settings(&self, s: Settings) -> Result<()> {
        s.save(&self.shared.db)?;
        *self.shared.settings.write().unwrap_or_else(PoisonError::into_inner) = s;
        self.shared.notify();
        Ok(())
    }

    /// Queues failed files again and rescans folders that could not be read.
    pub fn retry_failures(&self) -> Result<()> {
        let roots: Vec<i64> = self.shared.db.write(|tx| {
            tx.execute(
                "UPDATE indexing_jobs SET status = 'queued', attempts = 0, not_before = 0 WHERE status = 'failed'",
                [],
            )?;
            let mut st = tx
                .prepare("SELECT DISTINCT root_id FROM indexing_errors WHERE stage = 'scan' AND root_id IS NOT NULL")?;
            let ids = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            tx.execute("DELETE FROM indexing_errors", [])?;
            Ok(ids)
        })?;
        for r in roots {
            self.shared.queue_scans(Some(r))?;
        }
        self.shared.notify();
        Ok(())
    }

    /// Blocks until nothing is queued, or the timeout passes. Meant for tests and tools.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            if self.status().is_ok_and(|s| s.state == "idle") {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.notify();
        for t in lock(&self.threads).drain(..) {
            let _ = t.join();
        }
    }
}

#[derive(Clone)]
struct ContentJob {
    id: i64,
    object: i64,
    root: i64,
    path: String,
    size: i64,
    modified: Option<i64>,
    attempts: i64,
}

impl Shared {
    fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn paused(&self) -> bool {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).paused
    }

    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }

    fn notify(&self) {
        self.changed.store(true, Relaxed);
        drop(lock(&self.wake.0));
        self.wake.1.notify_all();
    }

    fn sleep(&self, d: Duration) {
        let g = lock(&self.wake.0);
        if !self.stopped() {
            let _ = self.wake.1.wait_timeout(g, d);
        }
    }

    /// Waits while paused. Returns false when the engine is closing.
    fn ready(&self) -> bool {
        while self.paused() && !self.stopped() {
            self.sleep(TICK * 4);
        }
        !self.stopped()
    }

    fn status(&self) -> Result<Status> {
        let (queued, failed, scans, unconnected): (i64, i64, i64, i64) = self.db.read(|c| {
            Ok(c.query_row(
                "SELECT (SELECT count(*) FROM indexing_jobs WHERE status IN ('queued','running') AND kind = 'content'),
                        (SELECT count(*) FROM indexing_errors),
                        (SELECT count(*) FROM indexing_jobs WHERE status IN ('queued','running') AND kind = 'scan'),
                        (SELECT count(*) FROM objects WHERE relate_pending = 1 AND deleted_at IS NULL)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?)
        })?;
        let state = if self.paused() {
            "paused"
        } else if scans > 0 || self.scanning.load(Relaxed) {
            "scanning"
        } else if queued > 0 {
            "processing"
        } else if unconnected > 0 {
            "connecting"
        } else {
            "idle"
        };
        Ok(Status {
            state,
            current: lock(&self.current).clone(),
            scanned: self.scanned.load(Relaxed),
            queued,
            unconnected,
            failed,
            processed: self.processed.load(Relaxed),
        })
    }

    fn attach_root(&self, id: i64, path: &str) -> Result<()> {
        let available = Path::new(path).is_dir() && self.watch.add(path).is_ok();
        self.db.write(|tx| {
            tx.execute("UPDATE indexing_roots SET available = ?2 WHERE id = ?1", params![id, available])?;
            Ok(())
        })?;
        if available {
            self.queue_scans(Some(id))?;
        }
        Ok(())
    }

    fn queue_scans(&self, root: Option<i64>) -> Result<()> {
        self.db.write(|tx| {
            tx.execute(
                "INSERT INTO indexing_jobs(kind, root_id, queued_at)
                 SELECT 'scan', id, ?2 FROM indexing_roots WHERE available AND (?1 IS NULL OR id = ?1)
                 ON CONFLICT(root_id) WHERE kind = 'scan' DO UPDATE SET status = 'queued'",
                params![root, now_ms()],
            )?;
            Ok(())
        })
    }

    /// Reports an unexpected failure without ending the worker that hit it.
    fn report(&self, stage: &str, e: &Error) {
        eprintln!("matter: {stage}: {e}");
        self.sleep(Duration::from_secs(1));
    }

    // ---- scanning ----

    fn scan_loop(&self) {
        while self.ready() {
            match self.next_scan() {
                Ok(Some((job, root, path))) => {
                    self.scanned.store(0, Relaxed);
                    self.scanning.store(true, Relaxed);
                    let r = self.scan_root(job, root, &path);
                    self.scanning.store(false, Relaxed);
                    *lock(&self.current) = None;
                    self.notify();
                    if let Err(e) = r {
                        self.report("scan", &e);
                    }
                }
                Ok(None) => self.sleep(TICK * 4),
                Err(e) => self.report("scan queue", &e),
            }
        }
    }

    fn next_scan(&self) -> Result<Option<(i64, i64, String)>> {
        let sql = "SELECT j.id, r.id, r.path FROM indexing_jobs j JOIN indexing_roots r ON r.id = j.root_id
                   WHERE j.kind = 'scan' AND j.status = 'queued' ORDER BY j.id LIMIT 1";
        let next =
            self.db.read(|c| Ok(c.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?))?;
        if let Some((job, ..)) = &next {
            self.db.write(|tx| {
                tx.execute("UPDATE indexing_jobs SET status = 'running' WHERE id = ?1", [job])?;
                Ok(())
            })?;
        }
        Ok(next)
    }

    fn scan_root(&self, job: i64, root_id: i64, root: &str) -> Result<()> {
        let ex = Exclusions::new(&self.settings());
        if Path::new(root).is_dir() {
            {
                let _sync = lock(&self.sync);
                if self.root_exists(root_id)? {
                    scan::ensure_root_object(&self.db, root_id, root)?;
                }
            }
            let mut stack = vec![root.to_string()];
            while let Some(dir) = stack.pop() {
                // Leaving the job as 'running' makes the next start pick it up again.
                if !self.ready() {
                    return Ok(());
                }
                let _sync = lock(&self.sync);
                if !self.root_exists(root_id)? {
                    return Ok(());
                }
                let out = scan::sync_dir(&self.db, &ex, root_id, root, &dir)?;
                self.scanned.fetch_add(out.files as u64, Relaxed);
                self.changed.store(true, Relaxed);
                *lock(&self.current) = Some(dir);
                stack.extend(out.subdirs);
            }
        }
        self.db.write(|tx| {
            tx.execute("DELETE FROM indexing_jobs WHERE id = ?1 AND status = 'running'", [job])?;
            tx.execute("UPDATE indexing_roots SET last_scan_at = ?2 WHERE id = ?1", [root_id, now_ms()])?;
            Ok(())
        })
    }

    fn root_exists(&self, id: i64) -> Result<bool> {
        self.db
            .read(|c| Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM indexing_roots WHERE id = ?1)", [id], |r| r.get(0))?))
    }

    // ---- contents ----

    fn content_loop(&self) {
        let mut corpus = None;
        while self.ready() {
            let jobs = match self.claim_content(256) {
                Ok(j) => j,
                Err(e) => {
                    self.report("content queue", &e);
                    continue;
                }
            };
            if jobs.is_empty() {
                // Connections are worked out once contents are known, so most files are compared only once.
                match self.relate_some(&mut corpus) {
                    Ok(0) => {
                        corpus = None;
                        self.sleep(TICK * 4);
                    }
                    Ok(_) => {}
                    Err(e) => self.report("connections", &e),
                }
                continue;
            }
            corpus = None;
            let mut read = Vec::new();
            let mut opened = Instant::now();
            let width = self.settings().pace.parallel_reads();
            for group in jobs.chunks(width) {
                if !self.ready() {
                    return;
                }
                let started = Instant::now();
                if !self.scanning.load(Relaxed) {
                    *lock(&self.current) = Some(group[0].path.clone());
                }
                // Windows checks each file the first time a program opens it. That is waiting, not work,
                // so a few files are opened at once.
                let hashed: Vec<_> = std::thread::scope(|s| {
                    let running: Vec<_> = group.iter().map(|j| s.spawn(|| self.hash_content(j))).collect();
                    running.into_iter().map(|t| t.join().expect("hashing does not panic")).collect()
                });
                for (job, hashed) in group.iter().zip(hashed) {
                    read.extend(self.read_job(job.clone(), hashed));
                }
                self.rest(started);
                // Small groups share a transaction, which the text index handles far better.
                if opened.elapsed() > Duration::from_millis(1_200) {
                    self.save(std::mem::take(&mut read));
                    opened = Instant::now();
                }
            }
            self.save(read);
            if !self.scanning.load(Relaxed) {
                *lock(&self.current) = None;
            }
        }
    }

    /// Resting in proportion to the work done bounds the share of CPU and disk used.
    fn rest(&self, started: Instant) {
        let rest = match self.settings().pace {
            Pace::Gentle => started.elapsed() * 3,
            Pace::Balanced => started.elapsed() / 2,
            Pace::Full => Duration::ZERO,
        };
        if !rest.is_zero() {
            std::thread::sleep(rest.min(Duration::from_secs(2)));
        }
    }

    /// Works out the connections of a few pending objects. Returns how many were done.
    fn relate_some(&self, corpus: &mut Option<Corpus>) -> Result<usize> {
        if self.scanning.load(Relaxed) {
            return Ok(0);
        }
        let started = Instant::now();
        // Containers first: files look up the container they belong to.
        let ids: Vec<i64> = self.db.read(|c| {
            let mut st = c.prepare_cached(
                "SELECT id FROM objects WHERE relate_pending = 1 AND deleted_at IS NULL ORDER BY kind = 'file', id LIMIT 24",
            )?;
            let v = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(v)
        })?;
        if ids.is_empty() {
            return Ok(0);
        }
        let weights = self.settings().weights;
        if corpus.as_ref().is_none_or(Corpus::is_stale) {
            *corpus = Some(self.db.read(Corpus::load)?);
        }
        let corpus = corpus.as_mut().expect("loaded above");
        self.db.write(|tx| ids.iter().try_for_each(|id| relate::relate(tx, *id, &weights, corpus)))?;
        self.changed.store(true, Relaxed);
        self.rest(started);
        Ok(ids.len())
    }

    fn claim_content(&self, n: i64) -> Result<Vec<ContentJob>> {
        let select = "SELECT j.id, o.id, o.root_id, o.path, o.size, o.modified_at, j.attempts
                      FROM indexing_jobs j JOIN objects o ON o.id = j.object_id
                      WHERE j.kind = 'content' AND j.status = 'queued' AND j.not_before <= ?1 ORDER BY j.id LIMIT ?2";
        let any: bool = self.db.read(|c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM indexing_jobs WHERE kind = 'content' AND status = 'queued' AND not_before <= ?1)",
                [now_ms()],
                |r| r.get(0),
            )?)
        })?;
        if !any {
            return Ok(Vec::new());
        }
        self.db.write(|tx| {
            let jobs = tx
                .prepare_cached(select)?
                .query_map([now_ms(), n], |r| {
                    Ok(ContentJob {
                        id: r.get(0)?,
                        object: r.get(1)?,
                        root: r.get(2)?,
                        path: r.get(3)?,
                        size: r.get(4)?,
                        modified: r.get(5)?,
                        attempts: r.get(6)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for j in &jobs {
                tx.prepare_cached("UPDATE indexing_jobs SET status = 'running' WHERE id = ?1")?.execute([j.id])?;
            }
            Ok(jobs)
        })
    }

    /// The real path and hash of a file, or `None` when it is over the size limit.
    fn hash_content(&self, job: &ContentJob) -> Result<Option<(PathBuf, String)>> {
        let limit = self.settings().max_content_mb.saturating_mul(1 << 20);
        if job.size as u64 > limit {
            return Ok(None);
        }
        let path = self.db.read(|c| roots::authorized_path(c, job.object))?;
        let hash = hash_file(&path, limit, &self.stop).map_err(|e| Error::io(&job.path, e))?;
        Ok(hash.map(|h| (path, h)))
    }

    /// Reads the text of a hashed file where the format allows it.
    fn read_content(
        &self,
        job: &ContentJob,
        hashed: Result<Option<(PathBuf, String)>>,
    ) -> Result<(Option<String>, &'static str, Extracted)> {
        let none = Extracted::default;
        let Some((path, hash)) = hashed? else {
            return Ok((None, "too_large", none()));
        };
        let ext = filetype::extension(&job.path);
        if !filetype::has_reader(&ext, &job.path) {
            return Ok((Some(hash), "unsupported", none()));
        }
        if job.size as u64 > extract::MAX_FILE {
            return Ok((Some(hash), "too_large", none()));
        }
        match lock(&self.extractor).run(&path, &ext, || self.stopped()) {
            Ok(e) => {
                let status = match &e.text {
                    Some(t) if t.trim().is_empty() => "empty",
                    Some(_) => "extracted",
                    None => "metadata",
                };
                Ok((Some(hash), status, e))
            }
            // The bytes were readable, so the hash is kept and only the text is missing.
            Err(m) => Ok((Some(hash), "failed", Extracted { meta: vec![("error".into(), m)], ..none() })),
        }
    }

    /// Reads and analyses one file. Nothing is returned when the application is closing.
    fn read_job(&self, job: ContentJob, hashed: Result<Option<(PathBuf, String)>>) -> Option<ReadJob> {
        let outcome = self.read_content(&job, hashed);
        if self.stopped() {
            return None;
        }
        // Analysis happens before the transaction, so writers wait as little as possible.
        let (terms, refs) = match &outcome {
            Ok((_, _, Extracted { text: Some(t), .. })) => {
                (analyze::terms(t), analyze::references(t, &filetype::extension(&job.path)))
            }
            _ => Default::default(),
        };
        Some(ReadJob { job, outcome, terms, refs })
    }

    fn save(&self, read: Vec<ReadJob>) {
        if read.is_empty() {
            return;
        }
        if self.db.write(|tx| read.iter().try_for_each(|r| save_one(tx, r))).is_err() {
            // One bad file must not hold back the others in its group.
            for r in &read {
                if let Err(e) = self.db.write(|tx| save_one(tx, r)) {
                    self.report("content", &e);
                }
            }
        }
        self.processed.fetch_add(read.len() as u64, Relaxed);
        self.changed.store(true, Relaxed);
    }

    // ---- watching and notifying the interface ----

    fn watch_loop(&self) {
        let mut last_status = None;
        let mut last_change = Instant::now();
        let mut last_check = Instant::now();
        while !self.stopped() {
            std::thread::sleep(TICK);
            if !self.paused() {
                if let Err(e) = self.apply_changes() {
                    self.report("watch", &e);
                }
            }
            if last_check.elapsed() > ROOT_CHECK {
                last_check = Instant::now();
                if let Err(e) = self.check_roots() {
                    self.report("folders", &e);
                }
            }
            if last_change.elapsed() > TICK * 3 && self.changed.swap(false, Relaxed) {
                last_change = Instant::now();
                (self.sink)(EngineEvent::Changed);
                if let Ok(s) = self.status() {
                    if last_status.as_ref() != Some(&s) {
                        (self.sink)(EngineEvent::Status(s.clone()));
                        last_status = Some(s);
                    }
                }
            }
        }
    }

    fn apply_changes(&self) -> Result<()> {
        let dirty = self.watch.take();
        if dirty.overflow {
            self.queue_scans(None)?;
            self.notify();
        }
        if dirty.dirs.is_empty() {
            return Ok(());
        }
        let ex = Exclusions::new(&self.settings());
        let roots = self.db.read(roots::paths)?;
        let mut touched = false;
        let mut stack: Vec<String> = dirty.dirs.iter().filter_map(|d| d.to_str().map(String::from)).collect();
        let mut seen = std::collections::HashSet::new();
        while let Some(dir) = stack.pop() {
            if self.stopped() || !seen.insert(dir.to_lowercase()) {
                continue;
            }
            // Events for the root folder itself name its parent, which is not ours to read.
            let Some((id, root)) = roots.iter().find(|(_, r)| fsinfo::is_within(&dir, r)) else { continue };
            // A `.git` folder appearing changes what its parent is, but is not itself read.
            if ex.below(root, &dir) || !Path::new(root).is_dir() {
                continue;
            }
            if !Path::new(&dir).is_dir() {
                stack.extend(Path::new(&dir).parent().and_then(|p| p.to_str()).map(String::from));
                continue;
            }
            let _sync = lock(&self.sync);
            if !self.root_exists(*id)? {
                continue;
            }
            // The scan may not have reached this folder yet; it will, so skip it for now.
            let known: bool = self.db.read(|c| {
                Ok(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM objects WHERE path = ?1 AND deleted_at IS NULL)",
                    [&dir],
                    |r| r.get(0),
                )?)
            })?;
            if !known {
                if dir.to_lowercase() != root.to_lowercase() {
                    stack.extend(Path::new(&dir).parent().and_then(|p| p.to_str()).map(String::from));
                }
                continue;
            }
            let out = scan::sync_dir(&self.db, &ex, *id, root, &dir)?;
            touched |= out.changed > 0;
            for d in out.new_dirs {
                seen.remove(&d.to_lowercase());
                stack.push(d);
            }
        }
        if touched {
            self.notify();
        }
        Ok(())
    }

    /// Notices folders on drives that were disconnected or came back.
    fn check_roots(&self) -> Result<()> {
        for r in self.db.read(roots::list)? {
            let here = Path::new(&r.path).is_dir();
            if here && !r.available {
                self.attach_root(r.id, &r.path)?;
                self.notify();
            } else if !here && r.available {
                self.watch.remove(&r.path);
                self.db.write(|tx| {
                    tx.execute("UPDATE indexing_roots SET available = 0 WHERE id = ?1", [r.id])?;
                    Ok(())
                })?;
                self.notify();
            }
        }
        Ok(())
    }
}

struct ReadJob {
    job: ContentJob,
    outcome: Result<(Option<String>, &'static str, Extracted)>,
    terms: Vec<(String, i64)>,
    refs: Vec<analyze::Ref>,
}

fn save_one(tx: &Transaction, ReadJob { job, outcome, terms, refs }: &ReadJob) -> Result<()> {
    let gone = matches!(outcome, Err(Error::NotFound(_)))
        || matches!(outcome, Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound);
    // If the file changed meanwhile, the job was queued again and must stay.
    let done = "DELETE FROM indexing_jobs WHERE id = ?1 AND status = 'running'";
    match outcome {
        Ok((hash, status, e)) => {
            let current = tx.execute(
                "UPDATE objects SET hash = ?2, extraction_status = ?3, relate_pending = 1
                 WHERE id = ?1 AND size = ?4 AND modified_at IS ?5",
                params![job.object, hash, status, job.size, job.modified],
            )?;
            if current > 0 {
                store_content(tx, job, e, terms, refs)?;
            }
            tx.execute(done, [job.id])?;
        }
        // The scanner or the watcher records the deletion itself.
        Err(_) if gone => {
            tx.execute(done, [job.id])?;
        }
        Err(e) if job.attempts + 1 >= MAX_ATTEMPTS => {
            tx.execute(
                "UPDATE indexing_jobs SET status = 'failed', attempts = attempts + 1 WHERE id = ?1 AND status = 'running'",
                [job.id],
            )?;
            scan::record_error(tx, Some(job.root), Some(job.object), &job.path, "content", &e.to_string())?;
        }
        Err(_) => {
            let wait = 2_000 * 4_i64.pow(job.attempts as u32);
            tx.execute(
                "UPDATE indexing_jobs SET status = 'queued', attempts = attempts + 1, not_before = ?2 WHERE id = ?1 AND status = 'running'",
                [job.id, now_ms() + wait],
            )?;
        }
    }
    Ok(())
}

fn store_content(
    tx: &Transaction,
    job: &ContentJob,
    e: &Extracted,
    terms: &[(String, i64)],
    refs: &[analyze::Ref],
) -> Result<()> {
    let id = job.object;
    tx.execute("DELETE FROM indexing_errors WHERE path = ?1 AND stage = 'content'", [&job.path])?;
    for table in ["extracted_content", "object_terms", "object_refs", "object_metadata"] {
        tx.prepare_cached(&format!("DELETE FROM {table} WHERE object_id = ?1"))?.execute([id])?;
    }
    for (k, v) in &e.meta {
        if k == "error" {
            scan::record_error(tx, Some(job.root), Some(id), &job.path, "content", v)?;
        } else {
            tx.prepare_cached(
                "INSERT INTO object_metadata(object_id, key, value) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            )?
            .execute(params![id, k, v])?;
        }
    }
    if let Some(t) = &e.text {
        tx.prepare_cached(
            "INSERT INTO extracted_content(object_id, text, truncated, extracted_at) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![id, t, e.truncated, now_ms()])?;
    }
    let mut st = tx.prepare_cached(
        "INSERT INTO object_terms(object_id, term, count) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
    )?;
    for (t, n) in terms {
        st.execute(params![id, t, n])?;
    }
    let name: String = tx.query_row("SELECT name FROM objects WHERE id = ?1", [id], |r| r.get(0))?;
    for t in analyze::name_terms(&name) {
        st.execute(params![id, format!("{}{t}", analyze::NAME), 1])?;
    }
    let mut st = tx.prepare_cached(
        "INSERT INTO object_refs(object_id, how, raw, base) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
    )?;
    for r in refs {
        st.execute(params![id, r.how, r.raw, r.base])?;
    }
    Ok(())
}

/// BLAKE3 of a file, or `None` if it grew past the limit while being read.
fn hash_file(path: &Path, limit: u64, stop: &AtomicBool) -> std::io::Result<Option<String>> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0; 256 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(Some(hasher.finalize().to_hex().to_string()));
        }
        total += n as u64;
        if total > limit || stop.load(Relaxed) {
            return Ok(None);
        }
        hasher.update(&buf[..n]);
    }
}
