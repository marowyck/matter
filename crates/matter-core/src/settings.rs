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
        self
    }
}
