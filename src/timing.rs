//! With `GITKRAB_TIMING=1`, prints how long each step of the start takes, and
//! every git command after it, to find out what is slow on a given system.
//!
//! With `GITKRAB_TIMING=all`, GLib and GTK print their own debug messages in
//! between. These carry the time of day, which is why the lines here do too.

use std::sync::OnceLock;
use std::time::Instant;

use gtk::glib;

/// When the program started, if timing is switched on.
static START: OnceLock<Option<Instant>> = OnceLock::new();

/// Call first thing in `main`, while no other thread is running.
pub fn start() {
    START.get_or_init(|| {
        let setting = std::env::var_os("GITKRAB_TIMING")?;
        if setting == "all" && std::env::var_os("G_MESSAGES_DEBUG").is_none() {
            // SAFETY: no other thread is running yet that could read the
            // environment at the same time.
            unsafe { std::env::set_var("G_MESSAGES_DEBUG", "all") };
        }
        Some(Instant::now())
    });
    if let Some(before) = before_main() {
        mark(|| format!("main started, {before:.1} ms after the process was created"));
    }
}

/// How long Windows took to load the program and its DLLs before `main`.
#[cfg(windows)]
fn before_main() -> Option<f64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    if !enabled() {
        return None;
    }
    let zero = || FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user, mut now) =
        (zero(), zero(), zero(), zero(), zero());
    // SAFETY: the handle of the own process is always valid, and every
    // pointer is to a FILETIME that lives until the calls return.
    let ok = unsafe {
        GetSystemTimePreciseAsFileTime(&mut now);
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
    };
    // In units of 100 nanoseconds.
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    (ok != 0).then(|| ticks(now).saturating_sub(ticks(created)) as f64 / 10_000.0)
}

/// Only measured on Windows, where loading the DLLs takes long.
#[cfg(not(windows))]
fn before_main() -> Option<f64> {
    None
}

pub fn enabled() -> bool {
    START.get().is_some_and(Option::is_some)
}

/// Prints `what`, with the time of day and the time since the start, if
/// timing is switched on.
pub fn mark(what: impl FnOnce() -> String) {
    if let Some(Some(start)) = START.get() {
        let since_start = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!("gitkrab: {}  {since_start:7.1} ms  {}", time_of_day(), what());
    }
}

/// As GLib writes it in its messages, such as `20:40:59.583`.
fn time_of_day() -> String {
    match glib::DateTime::now_local() {
        Ok(now) => format!(
            "{}.{:03}",
            now.format("%H:%M:%S").map(|text| text.to_string()).unwrap_or_default(),
            now.microsecond() / 1000
        ),
        Err(_) => String::new(),
    }
}
