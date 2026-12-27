use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("Could not watch the folder: {0}")]
    Watch(#[from] notify::Error),
    #[error("This database was created by a newer version of Matter (schema {found}, supported {supported})")]
    NewerSchema { found: i64, supported: i64 },
    #[error("{0}")]
    Invalid(String),
    #[error("Object {0} no longer exists")]
    NotFound(i64),
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }
}
