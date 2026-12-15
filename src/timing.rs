//! With `GITKRAB_TIMING=1`, prints how long each step of the start takes, and
//! every git command after it, to find out what is slow on a given system.

use std::sync::OnceLock;
use std::time::Instant;

/// When the program started, if timing is switched on.
static START: OnceLock<Option<Instant>> = OnceLock::new();

/// Call first thing in `main`.
pub fn start() {
    START.get_or_init(|| std::env::var_os("GITKRAB_TIMING").map(|_| Instant::now()));
}

pub fn enabled() -> bool {
    START.get().is_some_and(Option::is_some)
}

/// Prints `what`, with the time since the start, if timing is switched on.
pub fn mark(what: impl FnOnce() -> String) {
    if let Some(Some(start)) = START.get() {
        eprintln!("gitkrab: {:7.1} ms  {}", start.elapsed().as_secs_f64() * 1000.0, what());
    }
}
