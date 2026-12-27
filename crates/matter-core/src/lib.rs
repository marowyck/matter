//! Matter's engine: discovers files, keeps a local database in step with the
//! filesystem and answers queries. It never writes to the files it indexes.

mod analyze;
pub mod backup;
pub mod collections;
pub mod db;
pub mod engine;
pub mod error;
pub mod extract;
pub mod filetype;
pub mod filter;
pub mod fsinfo;
pub mod graph;
pub mod query;
pub mod relate;
pub mod roots;
pub mod sample;
pub mod scan;
pub mod settings;
pub mod spaces;
pub mod tags;
pub mod timeline;
mod watch;

pub use engine::{Engine, EngineEvent, Status};
pub use error::{Error, Result};

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    fsinfo::to_ms(std::time::SystemTime::now())
}
