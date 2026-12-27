//! Matter's engine: discovers files, keeps a local database in step with the
//! filesystem and answers queries. It never writes to the files it indexes.

pub mod db;
pub mod engine;
pub mod error;
pub mod filetype;
pub mod fsinfo;
pub mod query;
pub mod roots;
pub mod scan;
pub mod settings;
mod watch;

pub use engine::{Engine, EngineEvent, Status};
pub use error::{Error, Result};

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    fsinfo::to_ms(std::time::SystemTime::now())
}
