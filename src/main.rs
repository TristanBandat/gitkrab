// On Windows, don't open a console next to the window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::IsTerminal;
use std::path::PathBuf;

use gitkrab::git::Repo;
use gitkrab::{timing, ui};
use gtk::prelude::*;
use gtk::{gio, glib};

const HELP: &str = "\
Shows the history of all branches and updates itself.

Usage: gitkrab [PATH]

PATH is any directory in a git repository; the default is the current one.

Options:
  -h, --help     Show this help
  -V, --version  Show the version";

/// Also the name of the icon and of the .desktop file.
const APP_ID: &str = "io.github.gitkrab";

fn main() -> glib::ExitCode {
    timing::start();
    let argument = std::env::args_os().nth(1);
    match argument.as_ref().and_then(|a| a.to_str()) {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return glib::ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("gitkrab {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        // People are used to typing `gitk --all`, and that is what this shows.
        Some("--all") => {}
        // Not a path: a directory with such a name can still be given as
        // ./--name.
        Some(option) if option.starts_with('-') => {
            eprintln!("gitkrab: unknown option {option}\n\n{HELP}");
            return glib::ExitCode::from(2);
        }
        _ => {}
    }
    let path = argument.filter(|a| a != "--all").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let repo = Repo::discover(&path);
    timing::mark(|| "repository found".into());
    if let Err(error) = &repo
        && std::io::stderr().is_terminal()
    {
        eprintln!("gitkrab: {error:#}");
        return glib::ExitCode::FAILURE;
    }

    // On Windows, by default GTK draws the window frame itself, which can't
    // snap to the screen edges. And it draws with the GPU, which makes resizing
    // slow and leaves a black border. Drawing with the CPU (cairo) is smooth
    // for a window like this one. Variables set by the user take precedence.
    #[cfg(windows)]
    for (name, value) in [("GTK_CSD", "0"), ("GSK_RENDERER", "cairo")] {
        if std::env::var_os(name).is_none() {
            // SAFETY: no other thread is running yet that could read the
            // environment at the same time.
            unsafe { std::env::set_var(name, value) };
        }
    }
    // The settings schemas and the icons come with the program, in "share"
    // next to it. GLib looks for that folder in the wrong place when the path
    // contains a folder named "lib" or "bin": it takes the folder above that
    // one as the installation, as with Chocolatey's
    // C:\ProgramData\chocolatey\lib\gitkrab\tools. Without the schemas,
    // GTK's color dialog ends the program (#62). So it goes first in the
    // folders GLib searches.
    #[cfg(windows)]
    if let Some(share) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("share")))
        .filter(|share| share.is_dir())
    {
        let others = std::env::var_os("XDG_DATA_DIRS");
        let dirs = std::iter::once(share).chain(others.iter().flat_map(std::env::split_paths));
        if let Ok(value) = std::env::join_paths(dirs) {
            // SAFETY: as above.
            unsafe { std::env::set_var("XDG_DATA_DIRS", value) };
        }
    }

    // The icons, built into the program by build.rs.
    gio::resources_register_include!("gitkrab.gresource").expect("the built-in files are valid");
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        // Every start opens its own window, for its own repository.
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    // Registering is where GLib looks for a D-Bus session bus, which Windows
    // usually doesn't have; GTK itself starts after it.
    app.connect_notify_local(Some("is-registered"), |app, _| {
        // It changes back when the program ends, which doesn't count.
        if app.is_registered() {
            timing::mark(|| "registered (D-Bus)".into());
        }
    });
    // GTK finds the icon under the application's ID, in the files above.
    app.connect_startup(|_| {
        timing::mark(|| "GTK started".into());
        gtk::Window::set_default_icon_name(APP_ID);
    });
    app.connect_activate(move |app| match &repo {
        Ok(repo) => ui::show_repo(app, repo.clone()),
        Err(error) => ui::show_chooser(app, &format!("{error:#}")),
    });
    timing::mark(|| "starting GTK".into());
    // GTK doesn't need to see the arguments; they are handled above.
    app.run_with_args::<&str>(&[])
}
