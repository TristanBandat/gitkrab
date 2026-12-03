use std::io::IsTerminal;
use std::path::PathBuf;

use gitk_live::git::Repo;
use gitk_live::ui;
use gtk::prelude::*;
use gtk::{gio, glib};

const HELP: &str = "\
Shows the history of all branches and updates itself.

Usage: gitk-live [PATH]

PATH is any directory in a git repository; the default is the current one.";

fn main() -> glib::ExitCode {
    let argument = std::env::args_os().nth(1);
    if argument.as_ref().is_some_and(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return glib::ExitCode::SUCCESS;
    }
    // People are used to typing `gitk --all`, and that is what this shows.
    let path = argument.filter(|a| a != "--all").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let repo = Repo::discover(&path);
    if let Err(error) = &repo
        && std::io::stderr().is_terminal()
    {
        eprintln!("gitk-live: {error:#}");
        return glib::ExitCode::FAILURE;
    }

    let app = gtk::Application::builder()
        .application_id("io.github.gitk_live")
        // Every start opens its own window, for its own repository.
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| match &repo {
        Ok(repo) => ui::show_repo(app, repo.clone()),
        Err(error) => ui::show_error(app, &format!("{error:#}")),
    });
    // GTK doesn't need to see the arguments; they are handled above.
    app.run_with_args::<&str>(&[])
}
