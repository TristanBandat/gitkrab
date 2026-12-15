//! Everything except the program entry point lives in this library, so the
//! integration tests in `tests/` can use it too.
//!
//! Only `ui` knows about GTK widgets. The other modules work without a display.

pub mod git;
pub mod graph;
pub mod patch;
pub mod settings;
pub mod snapshot;
pub mod timing;
pub mod ui;
pub mod watcher;
pub mod worker;
