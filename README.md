# gitk-live

Like `gitk --all`, but it refreshes itself. Commits, branch switches, rebases,
stashes, fetches, pushes and edits to tracked files show up within about a
second, without pressing Shift+F5. It only reads: no command in it changes your
repository.

## Install

Needs git, Rust 1.92 or newer and the GTK 4 development files (Fedora:
`gtk4-devel`, Debian/Ubuntu: `libgtk-4-dev`).

    cargo install --path .

Then run `gitk-live` in a repository, or `gitk-live PATH`.

To open a folder from the file manager with "Open With":

    cp gitk-live.desktop ~/.local/share/applications/

## Keys

| Key | Action |
|---|---|
| Up, Down, Page Up, Page Down, Home, End | Move through the commits |
| Ctrl+F | Search message, author, ref name or start of the commit ID |
| Enter, F3 / Shift+F3 | Next / previous match |
| Escape | From the search field back to the list |
| F5 | Read everything again (should not be necessary) |
| Ctrl+Q, Ctrl+W | Close |

## Good to know

- It never contacts a remote. `origin/...` moves when something else runs
  `git fetch`, `pull` or `push`.
- If the system runs out of file watches, a red bar says so and the program
  checks every 2 seconds instead.
- A detached HEAD moving in *another* linked worktree is only noticed with the
  next change or F5. Branches in other worktrees update normally.
- Diffs over 2 MB and lines over 2000 characters are cut off, with a note.
- Not included, unlike gitk: searching by path or changed text, the context
  menu, and gitk's settings.

## Development

    cargo test
    cargo clippy --all-targets -- -D warnings

[docs/rust-notes.md](docs/rust-notes.md) explains how the code works and which
Rust concepts it uses.
