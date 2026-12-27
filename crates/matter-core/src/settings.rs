//! User settings, stored as one JSON document.

use crate::{db::Db, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Gentle,
    Balanced,
    Full,
}

/// How much each kind of evidence counts, from 0 (ignored) to 1 (certain).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Weights {
    pub duplicate: f64,
    pub import: f64,
    pub repository: f64,
    pub link: f64,
    pub project: f64,
    pub mention: f64,
    pub version: f64,
    pub content: f64,
    pub entity: f64,
    pub title: f64,
    pub folder: f64,
    pub temporal: f64,
}

impl Pace {
    /// Files opened at the same time.
    pub fn parallel_reads(self) -> usize {
        match self {
            Pace::Gentle => 1,
            Pace::Balanced => 3,
            Pace::Full => 6,
        }
    }
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            duplicate: 1.0,
            import: 0.95,
            repository: 0.9,
            link: 0.9,
            project: 0.85,
            mention: 0.75,
            version: 0.7,
            content: 0.65,
            entity: 0.5,
            title: 0.4,
            folder: 0.4,
            temporal: 0.15,
        }
    }
}

impl Weights {
    fn clamp(&mut self) {
        for w in [
            &mut self.duplicate,
            &mut self.import,
            &mut self.repository,
            &mut self.link,
            &mut self.project,
            &mut self.mention,
            &mut self.version,
            &mut self.content,
            &mut self.entity,
            &mut self.title,
            &mut self.folder,
            &mut self.temporal,
        ] {
            *w = if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 };
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub paused: bool,
    pub pace: Pace,
    /// Folder names, or absolute paths, that are never entered.
    pub excluded_dirs: Vec<String>,
    /// Extensions without the dot.
    pub excluded_exts: Vec<String>,
    /// Larger files are indexed by metadata only.
    pub max_content_mb: u64,
    pub weights: Weights,
}

impl Default for Settings {
    fn default() -> Self {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Self {
            paused: false,
            pace: Pace::Balanced,
            excluded_dirs: list(&[
                ".git",
                ".hg",
                ".svn",
                "node_modules",
                "__pycache__",
                ".venv",
                "venv",
                ".next",
                ".cache",
                ".turbo",
                ".gradle",
                "$RECYCLE.BIN",
                "System Volume Information",
            ]),
            excluded_exts: list(&["tmp", "crdownload", "part"]),
            max_content_mb: 512,
            weights: Weights::default(),
        }
    }
}

impl Settings {
    pub fn load(c: &Connection) -> Result<Self> {
        let raw: Option<String> = c
            .query_row("SELECT value FROM application_settings WHERE key = 'settings'", [], |r| r.get(0))
            .optional()?;
        // Unreadable settings fall back to defaults rather than blocking startup.
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save(&self, db: &Db) -> Result<()> {
        let json = serde_json::to_string(self).expect("settings always serialize");
        db.write(|tx| {
            tx.execute(
                "INSERT INTO application_settings(key, value) VALUES ('settings', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [json],
            )?;
            Ok(())
        })
    }

    /// Trims entries and drops blanks and duplicates.
    pub fn normalized(mut self) -> Self {
        fn clean(v: &mut Vec<String>, f: impl Fn(&str) -> String) {
            let mut seen = std::collections::HashSet::new();
            *v = v.iter().map(|s| f(s.trim())).filter(|s| !s.is_empty() && seen.insert(s.to_lowercase())).collect();
        }
        clean(&mut self.excluded_dirs, |s| s.trim_end_matches(['\\', '/']).to_string());
        clean(&mut self.excluded_exts, |s| s.trim_start_matches('.').to_lowercase());
        self.max_content_mb = self.max_content_mb.clamp(1, 16_384);
        self.weights.clamp();
        self
    }
}
