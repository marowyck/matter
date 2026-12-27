//! The extraction process must be replaceable when it hangs or dies.

use matter_core::extract::Extractor;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
fn timeout_replaces_the_worker_and_the_next_file_works() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a.txt");
    fs::write(&p, "hello").unwrap();
    let mut x = Extractor::new(PathBuf::from(env!("CARGO_BIN_EXE_matter-extract")));
    x.timeout = Duration::ZERO;
    // A stop request and an exceeded time limit both end the worker.
    let started = Instant::now();
    assert!(x.run(&d.path().join("missing.txt"), "txt", || true).is_err());
    assert!(started.elapsed() < Duration::from_secs(5));
    x.timeout = Duration::from_secs(20);
    assert_eq!(x.run(&p, "txt", || false).unwrap().text.as_deref(), Some("hello"));
}

#[test]
fn a_program_that_is_not_a_worker_is_an_error_not_a_hang() {
    let mut x = Extractor::new(PathBuf::from("C:/does/not/exist.exe"));
    assert!(x.run(&PathBuf::from("a"), "txt", || false).unwrap_err().contains("could not start"));
}
