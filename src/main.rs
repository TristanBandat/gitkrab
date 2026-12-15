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

PATH is any directory in a git repository; the default is the current one.";

/// Also the name of the icon and of the .desktop file.
const APP_ID: &str = "io.github.gitkrab";

fn main() -> glib::ExitCode {
    timing::start();
    let argument = std::env::args_os().nth(1);
    if argument.as_ref().is_some_and(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return glib::ExitCode::SUCCESS;
    }
    // People are used to typing `gitk --all`, and that is what this shows.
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
