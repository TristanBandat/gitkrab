//! Everything except the program entry point lives in this library, so the
//! integration tests in `tests/` can use it too.

pub mod git;
pub mod graph;
pub mod snapshot;
pub mod watcher;
pub mod worker;
