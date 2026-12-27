//! Which database is open: the user's own, or the separate sample.

use matter_core::{backup, sample, Engine, EngineEvent, Error, Result};
use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError, RwLock},
};
use tauri::{AppHandle, Emitter};

struct Open {
    /// Empty only while databases are being swapped, or if reopening failed.
    engine: Option<Engine>,
    sample: bool,
}

pub struct Session {
    app: AppHandle,
    dir: PathBuf,
    open: RwLock<Open>,
    notice: Mutex<Option<String>>,
}

impl Session {
    pub fn start(app: AppHandle, dir: PathBuf) -> Result<Self> {
        let notice = backup::recover(&dir.join("matter.db"))?;
        let s = Self { app, dir, open: RwLock::new(Open { engine: None, sample: false }), notice: Mutex::new(notice) };
        let engine = s.engine(false)?;
        s.open.write().unwrap_or_else(PoisonError::into_inner).engine = Some(engine);
        Ok(s)
    }

    /// Checks and backs up the user's own index once a day, for as long as Matter runs.
    pub fn keep_backups(&self) {
        // The first screen comes before maintenance.
        std::thread::sleep(std::time::Duration::from_secs(30));
        loop {
            match backup::daily(&self.db_path(false)) {
                Ok(true) => {}
                Ok(false) => {
                    let text = "The database is damaged. Close and open Matter to restore the latest backup.";
                    *self.notice.lock().unwrap_or_else(PoisonError::into_inner) = Some(text.into());
                    let _ = self.app.emit("engine:notice", ());
                    return;
                }
                Err(e) => eprintln!("matter: daily backup: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    fn db_path(&self, sample: bool) -> PathBuf {
        self.dir.join(if sample { "sample.db" } else { "matter.db" })
    }

    fn engine(&self, sample: bool) -> Result<Engine> {
        let app = self.app.clone();
        let worker = std::env::current_exe().map_err(|e| Error::io("matter.exe", e))?;
        Engine::open(&self.db_path(sample), worker, move |ev| {
            // The window may already be closing; there is nobody left to tell.
            let _ = match ev {
                EngineEvent::Status(s) => app.emit("engine:status", s),
                EngineEvent::Changed => app.emit("engine:changed", ()),
            };
        })
    }

    pub fn with<T>(&self, f: impl FnOnce(&Engine) -> Result<T>) -> Result<T> {
        let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
        f(open.engine.as_ref().ok_or_else(|| Error::Invalid("The database is not open. Restart Matter.".into()))?)
    }

    pub fn is_sample(&self) -> bool {
        self.open.read().unwrap_or_else(PoisonError::into_inner).sample
    }

    /// The message about a recovery, shown once.
    pub fn take_notice(&self) -> Option<String> {
        self.notice.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub fn use_sample(&self, on: bool) -> Result<()> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        if open.sample == on && open.engine.is_some() {
            return Ok(());
        }
        // Opened before closing the current one, so a failure leaves everything as it was.
        let engine = self.engine(on)?;
        if on {
            let folder = sample::create(&self.dir)?;
            let known = engine.db().read(matter_core::roots::paths)?;
            if known.is_empty() {
                engine.add_root(&folder)?;
            }
        }
        open.engine = Some(engine);
        open.sample = on;
        drop(open);
        let _ = self.app.emit("engine:changed", ());
        Ok(())
    }

    pub fn restore(&self, name: &str) -> Result<()> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        let sample = open.sample;
        // Dropping the engine closes every connection to the file being replaced.
        open.engine = None;
        let done = backup::restore(&self.db_path(sample), name);
        open.engine = Some(self.engine(sample)?);
        drop(open);
        let _ = self.app.emit("engine:changed", ());
        done
    }
}
