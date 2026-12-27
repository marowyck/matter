//! Turns raw filesystem notifications into a set of folders to look at again.
//! On Windows `notify` is backed by ReadDirectoryChangesW.

use crate::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

#[derive(Default)]
pub struct Dirty {
    /// Folders whose contents changed.
    pub dirs: HashSet<PathBuf>,
    /// Notifications were lost, so only a full scan is reliable.
    pub overflow: bool,
}

pub struct Watch {
    watcher: Mutex<RecommendedWatcher>,
    dirty: Arc<Mutex<Dirty>>,
}

impl Watch {
    pub fn new() -> Result<Self> {
        let dirty: Arc<Mutex<Dirty>> = Arc::default();
        let sink = dirty.clone();
        let watcher = notify::recommended_watcher(move |ev: notify::Result<Event>| {
            let mut d = sink.lock().unwrap_or_else(PoisonError::into_inner);
            match ev {
                Ok(ev) if ev.need_rescan() => d.overflow = true,
                Ok(Event { kind: EventKind::Access(_), .. }) => {}
                Ok(ev) => d.dirs.extend(ev.paths.iter().filter_map(|p| p.parent().map(Path::to_path_buf))),
                Err(_) => d.overflow = true,
            }
        })?;
        Ok(Self { watcher: Mutex::new(watcher), dirty })
    }

    pub fn add(&self, path: &str) -> Result<()> {
        let mut w = self.watcher.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(w.watch(Path::new(path), RecursiveMode::Recursive)?)
    }

    pub fn remove(&self, path: &str) {
        // Failing to unwatch means it was not being watched.
        let _ = self.watcher.lock().unwrap_or_else(PoisonError::into_inner).unwatch(Path::new(path));
    }

    pub fn take(&self) -> Dirty {
        std::mem::take(&mut *self.dirty.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
